use std::{
    fs,
    path::{Path, PathBuf},
};

use evdev::Device;

const TAG: &str = "[ds4u daemon]";

pub struct InputGrab {
    devices: Vec<Device>,
}

impl InputGrab {
    pub fn acquire_for(hidraw_path: &str) -> Self {
        let mut devices = Vec::new();

        let Some(target) = hid_parent_syspath(hidraw_path) else {
            eprintln!("{TAG} input grab: no HID parent found for {hidraw_path}");
            return Self { devices };
        };

        let entries = match fs::read_dir("/sys/class/input") {
            Ok(e) => e,
            Err(e) => {
                eprintln!("{TAG} input grab: cannot read /sys/class/input: {e}");
                return Self { devices };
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

            match device.grab() {
                Ok(()) => {
                    println!("{TAG} grabbed {} (native input hidden)", devnode.display());
                    devices.push(device);
                }
                Err(e) => eprintln!(
                    "{TAG} could not grab {} ({e}); already grabbed by something else?",
                    devnode.display()
                ),
            }
        }

        Self { devices }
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
    }
}
