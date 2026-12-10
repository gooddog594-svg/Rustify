#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

fn main() -> std::process::ExitCode {
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            std::process::ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let options = eframe::NativeOptions::default();
    #[cfg(not(target_os = "android"))]
    {
        let mut args = std::env::args().skip(1);
        if let Some(arg) = args.next() {
            if arg != "--start-receiver" {
                return Err(format!("Unknown option: {arg}").into());
            }
            let port = match args.next() {
                None => None,
                Some(arg) if arg == "--receiver-port" => {
                    let port = args.next().ok_or("--receiver-port requires a port")?.parse::<u16>()?;
                    if port == 0 || args.next().is_some() {
                        return Err("Use --start-receiver [--receiver-port PORT] with a non-zero port".into());
                    }
                    Some(port)
                }
                Some(arg) => return Err(format!("Unknown option: {arg}").into()),
            };
            rustify_client::run_with_receiver(options, port)?;
            return Ok(());
        }
    }
    rustify_client::run(options)?;
    Ok(())
}
