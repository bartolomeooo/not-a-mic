#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod config;
mod dsp;
mod engine;
mod platform;

use anyhow::{Result, bail};
use config::Config;
use engine::Engine;
use std::path::PathBuf;
use std::time::Duration;

const HELP: &str = "\
PatchMic: mix any audio inputs into one virtual microphone

Usage: patchmic [options]

  --headless        run the saved mix without a window
  --list-devices    print audio devices and exit
  --config <file>   use another config file
  --help            show this help";

fn main() -> Result<()> {
    let (mut headless, mut list, mut path) = (false, false, None);
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--headless" => headless = true,
            "--list-devices" => list = true,
            "--config" => path = args.next().map(PathBuf::from),
            "--help" | "-h" => {
                println!("{HELP}");
                return Ok(());
            }
            other => bail!("unknown option {other}\n\n{HELP}"),
        }
    }

    let setup_error = platform::ensure_virtual_mic().err();

    if list {
        for d in engine::list_devices(&engine::host())? {
            let kind = match (d.input, d.output) {
                (true, true) => "in/out",
                (true, false) => "in",
                _ => "out",
            };
            let mark = if d.output && platform::is_virtual_output(&d.device.name) {
                "  [virtual mic]"
            } else {
                ""
            };
            println!("{kind:7} {}  ({}){mark}", d.device.name, d.device.id);
        }
        return Ok(());
    }

    let path = path.map_or_else(Config::default_path, Ok)?;
    let config = Config::load(&path)?;
    if headless {
        if let Some(e) = setup_error {
            return Err(e);
        }
        return run_headless(config);
    }

    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("PatchMic")
            .with_inner_size([620.0, 560.0])
            .with_min_inner_size([520.0, 380.0]),
        ..Default::default()
    };
    eframe::run_native(
        "patchmic",
        options,
        Box::new(move |cc| Ok(Box::new(app::App::new(cc, config, path)))),
    )
    .map_err(|e| anyhow::anyhow!("cannot open the window: {e}"))
}

fn run_headless(mut config: Config) -> Result<()> {
    let host = engine::host();
    if config.output.is_none() {
        config.output = engine::list_devices(&host)?
            .into_iter()
            .find(|d| d.output && platform::is_virtual_output(&d.device.name))
            .map(|d| d.device);
    }
    let Some(output) = config.output.clone() else {
        let help = platform::setup_help();
        bail!("no virtual microphone found. {} {}", help.text, help.command.unwrap_or_default());
    };
    let mut engine = Engine::new(config);
    println!("Mixing {} source(s) into {}", engine.sources.len(), output.name);
    let mut last = Vec::new();
    loop {
        let errors: Vec<String> = engine
            .output_error()
            .into_iter()
            .chain(engine.monitor_error())
            .chain(engine.sources.iter().filter_map(|s| s.error()))
            .collect();
        if errors != last {
            errors.iter().for_each(|e| eprintln!("error: {e}"));
            last = errors;
        }
        std::thread::sleep(Duration::from_secs(2));
        engine.collect_trash();
        if !last.is_empty() {
            engine.reconnect(&engine::list_devices(&host)?);
        }
    }
}
