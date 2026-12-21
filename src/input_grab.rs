use std::{
    fs,
    path::{Path, PathBuf},
};

use evdev::{Device, KeyCode, PropType};

const TAG: &str = "[ds4u daemon]";

pub struct InputGrab {
    devices: Vec<Device>,
    touchpad: Vec<Device>,
    touchpad_grabbed: bool,
}

impl InputGrab {
    pub fn acquire_for(hidraw_path: &str, grab_motion: bool) -> Self {
        let mut grab = Self {
            devices: Vec::new(),
            touchpad: Vec::new(),
            touchpad_grabbed: false,
        };

        let Some(target) = hid_parent_syspath(hidraw_path) else {
            eprintln!("{TAG} input grab: no HID parent found for {hidraw_path}");
            return grab;
        };

        let entries = match fs::read_dir("/sys/class/input") {
            Ok(e) => e,
            Err(e) => {
                eprintln!("{TAG} input grab: cannot read /sys/class/input: {e}");
                return grab;
            }
        };

        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(name) = name.to_str().filter(|n| n.starts_with("event")) else {
                continue;
            };

            let Ok(real) = fs::canonicalize(entry.path()) else {
                continue;
            };
            if real.to_string_lossy().contains("/virtual/") || !real.starts_with(&target) {
                continue;
            }

            let devnode = Path::new("/dev/input").join(name);

            let mut device = match Device::open(&devnode) {
                Ok(d) => d,
                Err(e) => {
                    eprintln!("{TAG} could not open {}: {}", devnode.display(), e);
                    continue;
                }
            };

            let keys = device.supported_keys();
            let is_gamepad = keys.is_some_and(|k| k.contains(KeyCode::BTN_SOUTH));
            let is_touchpad = keys.is_some_and(|k| k.contains(KeyCode::BTN_TOUCH));
            let is_motion = device.properties().contains(PropType::ACCELEROMETER);

            if is_gamepad || (is_motion && grab_motion) {
                match device.grab() {
                    Ok(()) => {
                        println!("{TAG} grabbed {} (native input hidden)", devnode.display());
                        grab.devices.push(device);
                    }
                    Err(e) => eprintln!(
                        "{TAG} could not grab {} ({e}); already grabbed by something else?",
                        devnode.display()
                    ),
                }
            } else if is_touchpad {
                grab.touchpad.push(device);
            }
        }

        grab
    }

    pub fn set_touchpad_grab(&mut self, grab: bool) {
        if self.touchpad_grabbed == grab {
            return;
        }
        for d in &mut self.touchpad {
            let res = if grab { d.grab() } else { d.ungrab() };
            if let Err(e) = res {
                eprintln!(
                    "{TAG} touchpad {}: {e}",
                    if grab { "grab" } else { "release" }
                );
            }
        }
        self.touchpad_grabbed = grab;
    }
}

fn hid_parent_syspath(hidraw_path: &str) -> Option<PathBuf> {
    let name = Path::new(hidraw_path).file_name()?;
    fs::canonicalize(Path::new("/sys/class/hidraw").join(name).join("device")).ok()
}

impl Drop for InputGrab {
    fn drop(&mut self) {
        for d in &mut self.devices {
            let _ = d.ungrab();
        }
        if self.touchpad_grabbed {
            for d in &mut self.touchpad {
                let _ = d.ungrab();
            }
        }
    }
}
