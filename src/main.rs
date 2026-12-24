#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
mod config;
mod dsp;
mod engine;
mod platform;
mod ui;
mod update;

use anyhow::{Context, Result, anyhow, bail};
use config::Config;
use engine::Engine;
use platform::{Platform, System};
use std::path::PathBuf;
use std::time::Duration;

const HELP: &str = "\
Not a Mic: mix any audio inputs into one virtual microphone

Usage: not-a-mic [options]

  --headless        run the saved mix without a window
  --install-mic     add the virtual microphone to the system
  --uninstall-mic   remove the virtual microphone from the system
  --list-devices    print audio devices
  --config <file>   use another config file
  --help            show this help";

fn main() -> Result<()> {
    let (mut headless, mut path) = (false, None);
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--headless" => headless = true,
            "--config" => path = Some(args.next().context("--config needs a file")?.into()),
            "--install-mic" => return System::install_mic(),
            "--uninstall-mic" => return System::uninstall_mic(),
            "--list-devices" => return print_devices(),
            "--help" | "-h" => {
                println!("{HELP}");
                return Ok(());
            }
            other => bail!("unknown option {other}\n\n{HELP}"),
        }
    }
    let path: PathBuf = path.map_or_else(Config::default_path, Ok)?;
    if headless { run_headless(Config::load(&path)?) } else { run_window(path) }
}

fn window_icon() -> eframe::egui::IconData {
    if cfg!(target_os = "macos") {
        return Default::default();
    }
    let png = include_bytes!("../assets/window-icon.png");
    eframe::icon_data::from_png_bytes(png).unwrap_or_default()
}

fn run_window(path: PathBuf) -> Result<()> {
    let (config, warning) = Config::load_or_reset(&path);
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("Not a Mic")
            .with_icon(window_icon())
            .with_inner_size([460.0, 680.0])
            .with_min_inner_size([400.0, 420.0]),
        persistence_path: Some(path.with_file_name("window.ron")),
        ..Default::default()
    };
    eframe::run_native(
        "not-a-mic",
        options,
        Box::new(move |cc| Ok(Box::new(ui::App::new(cc, config, path, warning)?))),
    )
    .map_err(|e| anyhow!("cannot open the window: {e}"))
}

fn run_headless(config: Config) -> Result<()> {
    System::prepare_mic()?;
    let host = audio::host();
    let mut engine = Engine::new(config);
    println!("Mixing {} sources into {}", engine.sources().len(), System::MIC_NAME);
    let mut reported = Vec::new();
    loop {
        let errors: Vec<String> = engine
            .mic_error()
            .into_iter()
            .chain(engine.monitor_error())
            .chain(engine.sources().iter().filter_map(|s| s.error()))
            .collect();
        if errors != reported {
            errors.iter().for_each(|e| eprintln!("error: {e}"));
            reported = errors;
        }
        std::thread::sleep(Duration::from_secs(2));
        engine.collect_trash();
        engine.tick(&audio::Snapshot::take(&host)?);
    }
}

fn print_devices() -> Result<()> {
    let devices = audio::list_devices(&audio::host())?;
    for d in &devices {
        let direction = match (d.input, d.output) {
            (true, true) => "in/out",
            (true, false) => "in",
            _ => "out",
        };
        println!("{direction:7} {}  ({})", d.device.name, d.device.id);
    }
    for app in System::list_apps() {
        println!("app     {}", app.device.name);
    }
    let state = if System::mic_present(&devices) { "ready" } else { "not installed" };
    println!("\nVirtual microphone: {state}");
    Ok(())
}
