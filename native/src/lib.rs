use std::{env, process::Command};

/// Construct the discovery-only receiver command without starting a process.
pub fn receiver_command(name: &str, bitrate: &str, port: Option<u16>) -> Result<Command, String> {
    validate_receiver_options(name, bitrate, port)?;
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

fn validate_receiver_options(name: &str, bitrate: &str, port: Option<u16>) -> Result<(), String> {
    if name.trim().is_empty() || name.starts_with('-') || name.chars().any(char::is_control) {
        return Err("Receiver name must be nonempty and contain no control characters or leading dash".into());
    }
    if !matches!(bitrate, "96" | "160" | "320") {
        return Err("Receiver bitrate must be 96, 160 or 320".into());
    }
    if port == Some(0) {
        return Err("Receiver port must be between 1 and 65535".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::validate_receiver_options;

    #[test]
    fn accepts_supported_receiver_options() {
        for bitrate in ["96", "160", "320"] {
            assert!(validate_receiver_options("Rustify", bitrate, None).is_ok());
            assert!(validate_receiver_options("Living room", bitrate, Some(65535)).is_ok());
        }
    }

    #[test]
    fn rejects_invalid_receiver_options() {
        for name in ["", " ", "-bad", "bad\nname", "bad\0name"] {
            assert!(validate_receiver_options(name, "160", None).is_err());
        }
        assert!(validate_receiver_options("Rustify", "128", None).is_err());
        assert!(validate_receiver_options("Rustify", "160", Some(0)).is_err());
    }
}
