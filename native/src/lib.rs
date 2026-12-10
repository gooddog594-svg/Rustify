use std::{env, process::Command};

/// Construct the discovery-only receiver command without starting a process.
pub fn receiver_command(name: &str, bitrate: &str, port: Option<u16>) -> Result<Command, String> {
    let exe = env::current_exe().map_err(|err| format!("Cannot locate Rustify: {err}"))?;
    let engine = exe.with_file_name(if cfg!(windows) { "librespot.exe" } else { "librespot" });
    if !engine.is_file() {
        return Err(format!(
            "Playback engine missing: {}. Extract the entire Rustify package together.",
            engine.display()
        ));
    }
    let mut command = Command::new(engine);
    // Keep the receiver in discovery mode even if another librespot installation
    // set environment options for browser login, an access token, or caching.
    for (key, _) in env::vars_os() {
        if key.to_string_lossy().to_ascii_uppercase().starts_with("LIBRESPOT_") {
            command.env_remove(key);
        }
    }
    command
        .arg("--name")
        .arg(name)
        .arg("--bitrate")
        .arg(bitrate)
        .args(["--disable-audio-cache", "--disable-credential-cache"]);
    if let Some(port) = port {
        command.arg("--zeroconf-port").arg(port.to_string());
    }
    Ok(command)
}
