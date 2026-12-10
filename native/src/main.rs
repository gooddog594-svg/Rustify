use std::{env, process::ExitCode};

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let mut args = env::args().skip(1);
    let mut name = String::from("Rustify");
    let mut bitrate = String::from("160");
    let mut port = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--help" | "-h" => {
                println!("Rustify — Spotify Connect receiver");
                println!("Usage: Rustify [--name DEVICE_NAME] [--bitrate 96|160|320] [--port PORT]");
                println!("Select the receiver in Spotify on another device on the same network.");
                println!("A compatible Spotify Premium account is required.");
                return Ok(());
            }
            "--version" | "-V" => {
                println!("Rustify {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            "--bitrate" => match args.next() {
                Some(value) if matches!(value.as_str(), "96" | "160" | "320") => bitrate = value,
                _ => return Err("--bitrate must be 96, 160 or 320".into()),
            },
            "--name" => match args.next() {
                Some(value) if !value.trim().is_empty() && !value.starts_with('-') => name = value,
                _ => return Err("--name requires a device name".into()),
            },
            "--port" => {
                port = Some(
                    args.next()
                        .and_then(|value| value.parse::<u16>().ok())
                        .filter(|&value| value > 0)
                        .ok_or("--port must be between 1 and 65535")?,
                );
            }
            "--login" => return Err("Use Spotify Connect to select this receiver from another device.".into()),
            _ => return Err(format!("Unknown option: {arg}. Try --help.")),
        }
    }
    let mut command = rustify::receiver_command(&name, &bitrate, port)?;
    println!("Select {name} in Spotify on another device on the same network.");
    let status = command.status().map_err(|err| format!("Cannot start playback engine: {err}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("Playback engine exited: {status}"))
    }
}
