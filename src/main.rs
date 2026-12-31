#![forbid(unsafe_code)]
use self::ipc::IpcClient;
use crate::app::DS4UApp;
use std::env;

mod app;
mod automation;
mod backend;
mod common;
mod daemon;
mod dualsense;
mod firmware;
mod firmware_controller;
mod haptics_stream;
mod input_grab;
mod input_poller;
mod inputs;
mod ipc;
mod locale;
mod motion;
mod profiles;
mod settings;
mod state;
mod style;
mod theme;
mod transform;
mod uhid;
mod ui;
mod usb_haptics;
mod util;
mod virtual_gamepad;

rust_i18n::i18n!("locales", fallback = "en");

fn main() -> Result<(), eframe::Error> {
    let args: Vec<String> = env::args().collect();
    locale::apply(&settings::SettingsManager::new().load().language);
    if args.iter().any(|a| a == "--daemon") {
        daemon::run_daemon();
        return Ok(());
    }

    const CLI: &[&str] = &[
        "--status",
        "--list-profiles",
        "--switch-profile",
        "--reload-profile",
    ];
    match args.get(1).map(String::as_str) {
        Some("-h" | "--help") => {
            println!(
                "usage: ds4u [--daemon|--status|--list-profiles|--switch-profile <name>|--reload-profile|--version]"
            );
            return Ok(());
        }
        Some("-v" | "--version") => {
            println!("ds4u {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        Some(f) if CLI.contains(&f) => {
            let addr = ipc::daemon_endpoint();
            let mut client = match IpcClient::try_connect(&addr) {
                Some(c) => c,
                None => {
                    eprintln!("ds4u daemon is not running");
                    std::process::exit(1);
                }
            };

            match args[1].as_str() {
                "--list-profiles" => {
                    match client.list_profiles() {
                        Ok(list) => {
                            for name in list {
                                println!("{}", name);
                            }
                        }
                        Err(e) => {
                            eprintln!("error: {}", e);
                            std::process::exit(1);
                        }
                    }
                    return Ok(());
                }
                "--switch-profile" => {
                    let name = args.get(2).map(|s| s.as_str()).unwrap_or_else(|| {
                        eprintln!("usage: ds4u --switch-profile <name>");
                        std::process::exit(1);
                    });
                    match client.switch_profile(name) {
                        Ok(_) => println!("switched to profile '{}'", name),
                        Err(e) => {
                            eprintln!("error: {}", e);
                            std::process::exit(1);
                        }
                    }
                    return Ok(());
                }
                "--reload-profile" => {
                    match client.reload_profile() {
                        Ok(_) => println!("profile reloaded"),
                        Err(e) => {
                            eprintln!("error: {}", e);
                            std::process::exit(1);
                        }
                    }
                    return Ok(());
                }
                "--status" => {
                    match client.get_controller_info() {
                        Ok(Some((serial, pid, is_bt))) => println!(
                            "connected  serial={}  pid={:#06x}  {}",
                            serial,
                            pid,
                            if is_bt { "bluetooth" } else { "usb" }
                        ),
                        Ok(None) => println!("no device"),
                        Err(e) => {
                            eprintln!("error: {}", e);
                            std::process::exit(1);
                        }
                    }
                    if let Ok(b) = client.get_battery() {
                        println!("battery    {:?}", b)
                    }
                    if let Ok(name) = client.get_active_profile() {
                        println!("profile    {}", name);
                    }
                    return Ok(());
                }
                "--reset-input" => {
                    match client.clear_input_transform() {
                        Ok(_) => println!("input processing reset (until profile reload)"),
                        Err(e) => {
                            eprintln!("error: {}", e);
                            std::process::exit(1);
                        }
                    }
                    return Ok(());
                }
                _ => {}
            }
        }
        Some(other) => {
            eprintln!("unknown argument: {other}");
            std::process::exit(2);
        }
        None => {}
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1200.0, 800.0])
            .with_min_inner_size([1000.0, 700.0]),
        ..Default::default()
    };

    eframe::run_native(
        "DS4U",
        options,
        Box::new(|cc| {
            egui_extras::install_image_loaders(&cc.egui_ctx);
            Ok(Box::new(DS4UApp::new()))
        }),
    )
}
