use std::{
    io::{BufRead, BufReader},
    process::{Child, Stdio},
    sync::{Arc, atomic::{AtomicBool, Ordering}},
    thread,
};

pub const DEVICE_NAME: &str = "Rustify";

pub struct Receiver {
    child: Child,
    audio_key_error: Arc<AtomicBool>,
}

impl Receiver {
    pub fn start(port: Option<u16>) -> Result<Self, String> {
        let mut command = rustify::receiver_command(DEVICE_NAME, "160", port)?;
        command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x08000000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = command.spawn().map_err(|err| format!("Could not start the receiver: {err}"))?;
        let audio_key_error = Arc::new(AtomicBool::new(false));
        let flag = audio_key_error.clone();
        if let Some(stderr) = child.stderr.take() {
            thread::spawn(move || {
                for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                    if line.to_ascii_lowercase().contains("audio key error 0 1") {
                        flag.store(true, Ordering::Relaxed);
                    }
                }
            });
        }
        Ok(Self { child, audio_key_error })
    }

    pub fn exited(&mut self) -> Option<String> {
        match self.child.try_wait() {
            Ok(None) => None,
            Ok(Some(status)) => Some(format!("Receiver exited ({status}).")),
            Err(err) => Some(format!("Could not check the receiver: {err}")),
        }
    }

    pub fn audio_key_error(&self) -> bool {
        self.audio_key_error.load(Ordering::Relaxed)
    }
}

impl Drop for Receiver {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
