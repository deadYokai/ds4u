use std::{
    collections::HashSet,
    fs,
    path::Path,
    thread,
    time::{Duration, Instant},
};

use bluer::{Address, Session};

use crate::{
    dualsense::BatteryInfo,
    inputs::{BTN_OPTIONS, BTN_PS, ControllerState, DPAD_E, DPAD_NEUTRAL, DPAD_W},
    settings::{GameRule, Settings, SettingsManager},
};

const SETTINGS_REFRESH: Duration = Duration::from_secs(2);
const POWER_OFF_HOLD: Duration = Duration::from_millis(1500);
const ARGS_PER_PROCESS: usize = 8;

pub struct SettingsCache {
    settings: Settings,
    loaded: Instant,
}

impl SettingsCache {
    pub fn new() -> Self {
        Self {
            settings: SettingsManager::new().load(),
            loaded: Instant::now(),
        }
    }

    pub fn get(&mut self) -> &Settings {
        if self.loaded.elapsed() >= SETTINGS_REFRESH {
            self.settings = SettingsManager::new().load();
            self.loaded = Instant::now();
        }
        &self.settings
    }
}

pub fn process_names() -> HashSet<String> {
    let mut names = HashSet::new();
    let Ok(dir) = fs::read_dir("/proc") else {
        return names;
    };
    for entry in dir.flatten() {
        let file_name = entry.file_name();
        let Some(pid) = file_name
            .to_str()
            .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
        else {
            continue;
        };
        let base = Path::new("/proc").join(pid);
        if let Ok(comm) = fs::read_to_string(base.join("comm")) {
            names.insert(comm.trim().to_lowercase());
        }
        if let Ok(cmdline) = fs::read(base.join("cmdline")) {
            for arg in cmdline.split(|b| *b == 0).take(ARGS_PER_PROCESS) {
                let arg = String::from_utf8_lossy(arg);
                let leaf = arg.rsplit(['/', '\\']).next().unwrap_or("");
                if !leaf.is_empty() {
                    names.insert(leaf.to_lowercase());
                }
            }
        }
    }
    names
}

pub fn pattern_matches(pattern: &str, name: &str) -> bool {
    let p = pattern.trim().to_lowercase();
    let core = p.trim_matches('*');
    if core.is_empty() {
        return false;
    }
    match (p.starts_with('*'), p.ends_with('*')) {
        (true, true) => name.contains(core),
        (true, false) => name.ends_with(core),
        (false, true) => name.starts_with(core),
        (false, false) => name == core,
    }
}

pub fn find_rule<'a>(rules: &'a [GameRule], names: &HashSet<String>) -> Option<&'a GameRule> {
    rules
        .iter()
        .find(|r| names.iter().any(|n| pattern_matches(&r.process, n)))
}

pub fn next_profile(names: &[String], current: &str, step: i32) -> Option<String> {
    if names.len() < 2 {
        return None;
    }
    let idx = names.iter().position(|n| n == current).unwrap_or(0) as i32;
    let next = (idx + step).rem_euclid(names.len() as i32) as usize;
    Some(names[next].clone())
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ShortcutAction {
    NextProfile,
    PrevProfile,
    PowerOff,
}

pub struct ShortcutTracker {
    prev_dpad: u8,
    hold_start: Option<Instant>,
    hold_fired: bool,
}

impl Default for ShortcutTracker {
    fn default() -> Self {
        Self {
            prev_dpad: DPAD_NEUTRAL,
            hold_start: None,
            hold_fired: false,
        }
    }
}

impl ShortcutTracker {
    pub fn update(&mut self, st: &ControllerState, now: Instant) -> Option<ShortcutAction> {
        let prev_dpad = std::mem::replace(&mut self.prev_dpad, st.dpad);

        if st.buttons & BTN_PS == 0 {
            self.hold_start = None;
            self.hold_fired = false;
            return None;
        }

        if st.dpad != prev_dpad {
            match st.dpad {
                DPAD_E => return Some(ShortcutAction::NextProfile),
                DPAD_W => return Some(ShortcutAction::PrevProfile),
                _ => {}
            }
        }

        if st.buttons & BTN_OPTIONS != 0 {
            let start = *self.hold_start.get_or_insert(now);
            if !self.hold_fired && now.duration_since(start) >= POWER_OFF_HOLD {
                self.hold_fired = true;
                return Some(ShortcutAction::PowerOff);
            }
        } else {
            self.hold_start = None;
            self.hold_fired = false;
        }
        None
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PowerEvent {
    LowBattery(u8),
    IdleTimeout,
}

pub struct PowerMonitor {
    last_activity: Instant,
    low_notified: bool,
}

impl Default for PowerMonitor {
    fn default() -> Self {
        Self {
            last_activity: Instant::now(),
            low_notified: false,
        }
    }
}

fn is_engaged(st: &ControllerState) -> bool {
    let off_centre = |v: u8| v.abs_diff(128) > 40;
    st.buttons != 0
        || st.dpad != DPAD_NEUTRAL
        || st.touch_count > 0
        || st.l2 > 10
        || st.r2 > 10
        || off_centre(st.left_x)
        || off_centre(st.left_y)
        || off_centre(st.right_x)
        || off_centre(st.right_y)
}

impl PowerMonitor {
    pub fn update(
        &mut self,
        now: Instant,
        st: &ControllerState,
        battery: &BatteryInfo,
        s: &Settings,
        is_bt: bool,
    ) -> Option<PowerEvent> {
        if is_engaged(st) {
            self.last_activity = now;
        }

        let low = s.low_battery_percent;
        let discharging = battery.status == "Discharging";
        if low > 0 && discharging && battery.capacity <= low {
            if !self.low_notified {
                self.low_notified = true;
                return Some(PowerEvent::LowBattery(battery.capacity));
            }
        } else if !discharging || battery.capacity > low.saturating_add(5) {
            self.low_notified = false;
        }

        let minutes = s.idle_poweroff_minutes;
        if is_bt
            && minutes > 0
            && now.duration_since(self.last_activity) >= Duration::from_secs(minutes as u64 * 60)
        {
            self.last_activity = now;
            return Some(PowerEvent::IdleTimeout);
        }
        None
    }
}

pub fn notify(summary: String, body: String) {
    thread::spawn(move || {
        let _ = notify_rust::Notification::new()
            .appname("ds4u")
            .summary(&summary)
            .body(&body)
            .icon("input-gaming")
            .show();
    });
}

fn is_mac(s: &str) -> bool {
    let parts: Vec<&str> = s.split(':').collect();

    parts.len() == 6
        && parts
            .iter()
            .all(|p| p.len() == 2 && p.bytes().all(|b| b.is_ascii_hexdigit()))
}

pub fn bluetooth_disconnect(mac: &str) -> bool {
    if !is_mac(mac) {
        return false;
    }

    let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return false;
    };

    runtime.block_on(async {
        let Ok(address) = mac.parse::<bluer::Address>() else {
            return false;
        };

        let Ok(session) = bluer::Session::new().await else {
            return false;
        };

        let Ok(adapter) = session.default_adapter().await else {
            return false;
        };

        let Ok(device) = adapter.device(address) else {
            return false;
        };

        device.disconnect().await.is_ok()
    })
}
