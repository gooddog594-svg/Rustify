use std::{env, process::{Command, ExitCode}};

fn main() -> ExitCode {
    let mut args = env::args().skip(1);
    let mut name = String::from("Rustify");
    let mut oauth = false;
    let mut bitrate = String::from("160");
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--help" | "-h" => {
                println!("Rustify — Spotify Connect\nUsage: Rustify [--name DEVICE_NAME] [--login] [--bitrate 96|160|320]\n       Rustify --version\nSelect the device in Spotify on the same network. Premium required.");
                return ExitCode::SUCCESS;
            }
            "--version" | "-V" => {
                println!("Rustify {}", env!("CARGO_PKG_VERSION"));
                return ExitCode::SUCCESS;
            }
            "--login" => oauth = true,
            "--bitrate" => match args.next() {
                Some(value) if matches!(value.as_str(), "96" | "160" | "320") => bitrate = value,
                _ => { eprintln!("--bitrate must be 96, 160 or 320"); return ExitCode::FAILURE; }
            },
            "--name" => match args.next() {
                Some(value) if !value.trim().is_empty() && !value.starts_with('-') => name = value,
                _ => { eprintln!("--name requires a device name"); return ExitCode::FAILURE; }
            },
            _ => { eprintln!("Unknown option: {arg}. Try --help."); return ExitCode::FAILURE; }
        }
    }
    let exe = match env::current_exe() {
        Ok(path) => path,
        Err(err) => { eprintln!("Cannot locate Rustify: {err}"); return ExitCode::FAILURE; }
    };
    let engine = exe.with_file_name(if cfg!(windows) { "librespot.exe" } else { "librespot" });
    if !engine.is_file() {
        eprintln!("Playback engine missing: {}. Extract the entire Rustify package together.", engine.display());
        return ExitCode::FAILURE;
    }
    println!("Rustify — Spotify Connect");
    println!("Select {name} from the Spotify app's device list on the same network.");
    println!("A supported Spotify Premium account is required.");
    let mut command = Command::new(engine);
    command.arg("--name").arg(name).arg("--bitrate").arg(bitrate);
    if oauth {
        println!("Follow the Spotify browser authorization link shown by the engine.");
        command.arg("--enable-oauth");
    }
    match command.status() {
        Ok(status) if status.success() => ExitCode::SUCCESS,
        Ok(status) => { eprintln!("Playback engine exited: {status}"); ExitCode::FAILURE }
        Err(err) => { eprintln!("Cannot start playback engine: {err}"); ExitCode::FAILURE }
    }
}
