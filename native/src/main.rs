use std::{env, process::{Command, ExitCode}};

fn main() -> ExitCode {
    let exe = match env::current_exe() {
        Ok(path) => path,
        Err(err) => { eprintln!("Cannot locate Rustify: {err}"); return ExitCode::FAILURE; }
    };
    let engine = exe.with_file_name(if cfg!(windows) { "librespot.exe" } else { "librespot" });
    println!("Rustify — Spotify Connect");
    println!("Select Rustify from the Spotify app's device list on the same network.");
    println!("A supported Spotify Premium account is required.");
    match Command::new(engine).args(["--name", "Rustify"]).status() {
        Ok(status) if status.success() => ExitCode::SUCCESS,
        Ok(status) => { eprintln!("Playback engine exited: {status}"); ExitCode::FAILURE }
        Err(err) => { eprintln!("Cannot start playback engine: {err}"); ExitCode::FAILURE }
    }
}
