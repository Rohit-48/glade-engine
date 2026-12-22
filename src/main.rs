// The packaged game opens no console next to its window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::{path::PathBuf, process::ExitCode};

use anyhow::{Context, Result, bail, ensure};
use glade::{asset_path, headless, scene::Scene, style::Style};

const USAGE: &str =
    "usage: glade [--scene demo] [--shot out.png] [--timings] [--frame 120] [--awake]";
const SHOT_SIZE: (u32, u32) = (1920, 1080);

#[derive(Debug, PartialEq)]
struct Args {
    scene: String,
    frame: u32,
    /// When set, render one picture here instead of opening a window.
    shot: Option<PathBuf>,
    /// Print the GPU time of each pass instead of opening a window.
    timings: bool,
    /// Start with the lantern awake.
    awake: bool,
}

fn parse_args(args: impl IntoIterator<Item = String>) -> Result<Args> {
    let mut parsed = Args {
        scene: "demo".into(),
        frame: 120,
        shot: None,
        timings: false,
        awake: false,
    };
    let mut frame_given = false;
    let mut args = args.into_iter();
    while let Some(flag) = args.next() {
        let mut value = || args.next().with_context(|| format!("{flag} needs a value"));
        match flag.as_str() {
            "--scene" => parsed.scene = value()?,
            "--frame" => {
                parsed.frame = value()?.parse().context("--frame needs a whole number")?;
                frame_given = true;
            }
            "--shot" => parsed.shot = Some(value()?.into()),
            "--timings" => parsed.timings = true,
            "--awake" => parsed.awake = true,
            _ => bail!("unknown option {flag}\n{USAGE}"),
        }
    }
    ensure!(
        parsed.shot.is_some() || parsed.timings || !frame_given,
        "--frame only works together with --shot or --timings"
    );
    Ok(parsed)
}

fn run() -> Result<()> {
    let args = parse_args(std::env::args().skip(1))?;
    let mut scene = Scene::load(&args.scene)?;
    scene.awake = args.awake;
    if args.shot.is_none() && !args.timings {
        return glade::app::run(&args.scene, scene);
    }
    let style = Style::load(&asset_path("style.ron"))?;
    let (width, height) = SHOT_SIZE;
    if let Some(path) = args.shot {
        headless::render(&style, &scene, args.frame, width, height)?
            .save(&path)
            .with_context(|| format!("could not write {}", path.display()))?;
        log::info!("wrote frame {} to {}", args.frame, path.display());
    }
    if args.timings {
        let report = headless::timings(&style, &scene, args.frame, width, height)?;
        println!("{report}");
    }
    Ok(())
}

/// The packaged game has no console, so there the log goes to a file next to the save.
fn start_log() {
    // RUST_LOG overrides this. wgpu's own info messages are too chatty for normal use.
    let mut log = env_logger::Builder::from_env(
        env_logger::Env::default().default_filter_or("info,wgpu_core=warn,wgpu_hal=warn,naga=warn"),
    );
    if cfg!(not(debug_assertions)) {
        let folder = glade::save::folder();
        let file = std::fs::create_dir_all(&folder)
            .and_then(|()| std::fs::File::create(folder.join("glade.log")));
        // Without a log file the game still works.
        if let Ok(file) = file {
            log.target(env_logger::Target::Pipe(Box::new(file)));
        }
    }
    log.init();
}

/// Tells someone who double-clicked the packaged game why nothing happened.
fn show_failure(message: &str) {
    if cfg!(debug_assertions) || std::env::args().len() > 1 {
        return;
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW};
        let wide = |text: &str| -> Vec<u16> { text.encode_utf16().chain([0]).collect() };
        let (text, title) = (wide(message), wide("Glade"));
        // SAFETY: both texts end with a zero and outlive the call, and no parent window is passed.
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                text.as_ptr(),
                title.as_ptr(),
                MB_ICONERROR,
            );
        }
    }
    #[cfg(not(windows))]
    eprintln!("{message}");
}

fn main() -> ExitCode {
    start_log();
    if cfg!(not(debug_assertions)) {
        std::panic::set_hook(Box::new(|info| {
            log::error!("{info}");
            show_failure(&format!(
                "Glade stopped because of a mistake in it.\n\n{info}"
            ));
        }));
    }

    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            log::error!("{error:#}");
            show_failure(&format!("{error:#}"));
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(line: &str) -> Result<Args> {
        parse_args(line.split_whitespace().map(String::from))
    }

    #[test]
    fn screenshot_command_parses() {
        let args = parse("--scene demo --frame 7 --shot out.png").unwrap();
        assert_eq!(args.frame, 7);
        assert_eq!(args.shot, Some("out.png".into()));
        assert_eq!(parse("").unwrap().shot, None);
        assert!(parse("--timings --frame 3").unwrap().timings);
        assert!(parse("--awake").unwrap().awake);
    }

    #[test]
    fn mistakes_are_reported() {
        for line in [
            "--shot",
            "--frame x --shot a.png",
            "--frame 5",
            "--nope",
            "--scene",
        ] {
            assert!(parse(line).is_err(), "{line}");
        }
    }
}
