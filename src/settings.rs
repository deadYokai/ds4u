use std::{collections::HashMap, fs, path::PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct GameRule {
    pub process: String,
    pub profile: String,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum VirtualBackend {
    #[default]
    Uinput,
    Uhid,
}

fn default_low_battery() -> u8 {
    15
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme_id: String,
    pub profile: String,
    #[serde(default)]
    pub device_profiles: HashMap<String, String>,
    #[serde(default)]
    pub game_rules: Vec<GameRule>,
    #[serde(default)]
    pub shortcuts: bool,
    #[serde(default = "default_low_battery")]
    pub low_battery_percent: u8,
    #[serde(default)]
    pub idle_poweroff_minutes: u32,
    #[serde(default)]
    pub virtual_backend: VirtualBackend,
    #[serde(default)]
    pub language: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme_id: "default".into(),
            profile: String::new(),
            device_profiles: HashMap::new(),
            game_rules: Vec::new(),
            shortcuts: false,
            low_battery_percent: default_low_battery(),
            idle_poweroff_minutes: 0,
            virtual_backend: VirtualBackend::Uinput,
            language: "".to_string(), // follow system
        }
    }
}

impl Settings {
    pub fn profile_for(&self, device_id: &str) -> &str {
        self.device_profiles
            .get(device_id)
            .map(String::as_str)
            .unwrap_or(&self.profile)
    }

    pub fn set_profile_for(&mut self, device_id: &str, name: &str) {
        self.device_profiles
            .insert(device_id.to_string(), name.to_string());
        self.profile = name.to_string();
    }
}

pub struct SettingsManager {
    path: PathBuf,
}

impl SettingsManager {
    pub fn new() -> Self {
        let path = dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("ds4u")
            .join("settings.json");

        Self { path }
    }

    fn read(&self) -> Option<Settings> {
        let json = fs::read_to_string(&self.path).ok()?;
        serde_json::from_str(&json).ok()
    }

    pub fn load(&self) -> Settings {
        let Ok(json) = fs::read_to_string(&self.path) else {
            return Settings::default();
        };
        serde_json::from_str(&json).unwrap_or_else(|e| {
            eprintln!("[ds4u] settings.json unreadable ({e}); backed up to settings.json.bak");
            let _ = fs::copy(&self.path, self.path.with_extension("json.bak"));
            Settings::default()
        })
    }

    pub fn save(&self, settings: &Settings) {
        if let Some(parent) = self.path.parent() {
            let _ = fs::create_dir_all(parent);
        }

        let mut out = settings.clone();
        if let Some(disk) = self.read() {
            for (id, name) in disk.device_profiles {
                out.device_profiles.entry(id).or_insert(name);
            }
        }

        if let Ok(json) = serde_json::to_string_pretty(&out) {
            let _ = crate::util::write_atomic(&self.path, json.as_bytes());
        }
    }
}
