mod spotify;

use std::{sync::mpsc::{self, Receiver, TryRecvError}, thread};

use eframe::egui;
use spotify::{Action, Device, Login, Playlist, Session, Track, Update};

pub fn run(options: eframe::NativeOptions) -> eframe::Result {
    eframe::run_native(
        "Rustify",
        options,
        Box::new(|_| Ok(Box::new(Rustify::default()))),
    )
}

#[cfg(target_os = "android")]
#[no_mangle]
fn android_main(app: winit::platform::android::activity::AndroidApp) {
    let _ = run(eframe::NativeOptions {
        android_app: Some(app),
        ..Default::default()
    });
}

type Work = (Option<Session>, Result<Update, String>);

#[derive(Default)]
struct Rustify {
    session: Option<Session>,
    pending: Option<Receiver<Work>>,
    sign_in_url: Option<String>,
    query: String,
    results: Vec<Track>,
    displayed_query: String,
    next_search_offset: Option<u32>,
    playlists: Vec<Playlist>,
    tracks: Vec<Track>,
    view: View,
    playback: String,
    devices: Vec<Device>,
    notice: String,
    error: bool,
}

#[derive(Default, PartialEq)]
enum View {
    #[default]
    Search,
    Playlists,
}

impl Rustify {
    fn start(&mut self, ctx: &egui::Context, work: impl FnOnce() -> Work + Send + 'static) {
        let (sender, receiver) = mpsc::channel();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let _ = sender.send(work());
            ctx.request_repaint();
        });
        self.pending = Some(receiver);
        self.notice.clear();
        self.error = false;
    }

    fn login(&mut self, ctx: &egui::Context, client_id: &str) {
        match Login::new(client_id.to_owned()) {
            Ok(login) => {
                self.sign_in_url = Some(login.url.to_string());
                let browser_error = webbrowser::open(login.url.as_str()).err();
                self.start(ctx, move || match login.finish() {
                    Ok(session) => (Some(session), Ok(Update::Accepted)),
                    Err(error) => (None, Err(error)),
                });
                if let Some(error) = browser_error {
                    self.notice = format!("Browser could not open: {error}. Copy the sign-in link.");
                    self.error = true;
                }
            }
            Err(error) => {
                self.notice = error;
                self.error = true;
            }
        }
    }

    fn action(&mut self, ctx: &egui::Context, action: Action) {
        if let Some(mut session) = self.session.take() {
            self.start(ctx, move || {
                let result = session.run(action);
                (Some(session), result)
            });
        }
    }

    fn poll(&mut self) {
        let Some(receiver) = &self.pending else { return };
        let (session, result) = match receiver.try_recv() {
            Ok(work) => work,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => (None, Err("The Spotify request stopped unexpectedly.".into())),
        };
        let signed_in = self.sign_in_url.take().is_some();
        self.pending = None;
        self.session = session;
        self.error = false;
        self.notice = match result {
            Ok(Update::Search(page)) => {
                if page.offset == 0 {
                    self.results.clear();
                    self.displayed_query = page.query;
                }
                self.next_search_offset = page.next_offset;
                self.results.extend(page.tracks);
                if self.results.is_empty() { "No tracks found.".into() } else { String::new() }
            }
            Ok(Update::Playlists(playlists)) => {
                self.playlists = playlists;
                self.tracks.clear();
                if self.playlists.is_empty() { "No playlists found.".into() } else { String::new() }
            }
            Ok(Update::Tracks(tracks)) => {
                self.tracks = tracks;
                if self.tracks.is_empty() { "No playable tracks found in this playlist.".into() } else { String::new() }
            }
            Ok(Update::Playback(playback)) => {
                self.playback = playback;
                String::new()
            }
            Ok(Update::Devices(devices)) => {
                self.devices = devices;
                if self.devices.is_empty() {
                    "No devices found. Open Spotify on the device you want to use.".into()
                } else {
                    String::new()
                }
            }
            Ok(Update::Transferred) => {
                self.playback.clear();
                self.devices.clear();
                "Playback transfer accepted. Reload devices to see the active device.".into()
            }
            Ok(Update::Accepted) if signed_in => "Signed in to Spotify.".into(),
            Ok(Update::Accepted) => {
                self.playback.clear();
                "Playback command accepted.".into()
            }
            Err(error) => {
                self.error = true;
                error
            }
        };
    }

    fn track_rows(ui: &mut egui::Ui, tracks: &[Track], action: &mut Option<Action>) {
        for track in tracks {
            ui.horizontal_wrapped(|ui| {
                if ui.button("Play").clicked() {
                    *action = Some(Action::Track(track.uri.clone()));
                }
                ui.label(&track.name);
                ui.weak(&track.artists);
            });
        }
    }
}

impl eframe::App for Rustify {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.poll();
        let mut action = None;
        let mut sign_out = false;
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("Rustify");
            if self.pending.is_some() {
                ui.spinner();
            }
            if !self.notice.is_empty() {
                if self.error {
                    ui.colored_label(ui.visuals().error_fg_color, &self.notice);
                } else {
                    ui.label(&self.notice);
                }
            }
            if let Some(link) = &self.sign_in_url {
                ui.label("Complete sign-in in your browser, then return to Rustify.");
                if ui.button("Copy sign-in link").clicked() {
                    ctx.copy_text(link.clone());
                }
                return;
            }
            if self.session.is_none() && self.pending.is_none() {
                let id = option_env!("RUSTIFY_SPOTIFY_CLIENT_ID").unwrap_or_default().trim();
                if id.is_empty() {
                    ui.label("This build needs a Spotify app registration before it can sign in.");
                } else if ui.button("Sign in with Spotify").clicked() {
                    self.login(ctx, id);
                }
                return;
            }
            ui.add_enabled_ui(self.pending.is_none(), |ui| {
                ui.horizontal_wrapped(|ui| {
                    for (label, command) in [
                        ("Previous", Action::Previous), ("Play", Action::Resume),
                        ("Pause", Action::Pause), ("Next", Action::Next),
                        ("Refresh playback", Action::Status),
                    ] {
                        if ui.button(label).clicked() {
                            action = Some(command);
                        }
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Load devices").clicked() {
                        action = Some(Action::Devices);
                    }
                    if !self.devices.is_empty() {
                        ui.menu_button("Playback devices", |ui| {
                            for device in &self.devices {
                                let label = if device.active {
                                    format!("{} (active)", device.name)
                                } else if device.id.is_none() {
                                    format!("{} (unavailable)", device.name)
                                } else {
                                    device.name.clone()
                                };
                                let transferable = device.id.as_ref().filter(|_| !device.active);
                                if ui.add_enabled(transferable.is_some(), egui::Button::new(label)).clicked() {
                                    if let Some(id) = transferable {
                                        action = Some(Action::Transfer(id.clone()));
                                        ui.close_menu();
                                    }
                                }
                            }
                        });
                    }
                });
                ui.label(if self.playback.is_empty() {
                    "Playback uses your active Spotify device."
                } else {
                    &self.playback
                });
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    ui.selectable_value(&mut self.view, View::Search, "Search");
                    ui.selectable_value(&mut self.view, View::Playlists, "Playlists");
                    sign_out = ui.button("Sign out").clicked();
                });
                if self.view == View::Search {
                    ui.horizontal(|ui| {
                        let field = ui.add(egui::TextEdit::singleline(&mut self.query)
                            .hint_text("Track or artist").desired_width(160.0));
                        if (ui.button("Search").clicked()
                            || field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)))
                            && !self.query.trim().is_empty()
                        {
                            action = Some(Action::Search { query: self.query.trim().to_owned(), offset: 0 });
                        }
                    });
                } else if ui.button("Load playlists").clicked() {
                    action = Some(Action::Playlists);
                }
                egui::ScrollArea::vertical().show(ui, |ui| {
                    if self.view == View::Search {
                        if !self.displayed_query.is_empty() {
                            ui.weak(format!("Results for {}", self.displayed_query));
                        }
                        Self::track_rows(ui, &self.results, &mut action);
                        if let Some(offset) = self.next_search_offset {
                            if ui.button("Load more results").clicked() {
                                action = Some(Action::Search { query: self.displayed_query.clone(), offset });
                            }
                        }
                    } else {
                        for playlist in &self.playlists {
                            ui.horizontal_wrapped(|ui| {
                                if ui.button("Open").clicked() {
                                    action = Some(Action::Inspect(playlist.id.clone()));
                                }
                                if ui.button("Play").clicked() {
                                    action = Some(Action::Playlist(playlist.id.clone()));
                                }
                                ui.label(&playlist.name);
                            });
                        }
                        if !self.tracks.is_empty() {
                            ui.separator();
                            Self::track_rows(ui, &self.tracks, &mut action);
                        }
                    }
                });
            });
        });
        if sign_out {
            *self = Self::default();
        } else if let Some(action) = action {
            self.action(ctx, action);
        }
    }
}
