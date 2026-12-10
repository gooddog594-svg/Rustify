mod plugins;
#[cfg(not(target_os = "android"))]
mod receiver;
mod spotify;

use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
    time::{Duration, Instant},
};

use eframe::egui;
use spotify::{Action, Device, Login, Playback, Playlist, Session, Track, Update};

pub fn run(options: eframe::NativeOptions) -> eframe::Result {
    run_inner(options, false, None)
}

#[cfg(not(target_os = "android"))]
pub fn run_with_receiver(options: eframe::NativeOptions, port: Option<u16>) -> eframe::Result {
    run_inner(options, true, port)
}

fn run_inner(
    options: eframe::NativeOptions,
    #[cfg_attr(target_os = "android", allow(unused_variables))] start_receiver: bool,
    #[cfg_attr(target_os = "android", allow(unused_variables))] receiver_port: Option<u16>,
) -> eframe::Result {
    let plugins_path = plugins_path(&options);
    eframe::run_native(
        "Rustify",
        options,
        Box::new(move |_| {
            let mut client = Rustify::default();
            match plugins::Store::open(plugins_path) {
                Ok(store) => client.plugins = store,
                Err(error) => client.plugin_notice = error,
            }
            #[cfg(not(target_os = "android"))]
            if start_receiver {
                client.receiver = Some(receiver::Receiver::start(receiver_port).map_err(std::io::Error::other)?);
                client.show_receiver = true;
            }
            Ok(Box::new(client))
        }),
    )
}

#[cfg(target_os = "android")]
fn plugins_path(options: &eframe::NativeOptions) -> Option<PathBuf> {
    options.android_app.as_ref()?.internal_data_path()
        .map(|dir| dir.join("plugins.json"))
}

#[cfg(not(target_os = "android"))]
fn plugins_path(_: &eframe::NativeOptions) -> Option<PathBuf> {
    let dir = if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
    };
    dir.map(|dir| dir.join("Rustify").join("plugins.json"))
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
    playback: Option<Playback>,
    seek_ms: u64,
    volume_percent: u8,
    refresh_at: Option<Instant>,
    devices: Vec<Device>,
    notice: String,
    error: bool,
    show_plugins: bool,
    plugins: plugins::Store,
    plugin_source: String,
    plugin_notice: String,
    #[cfg(not(target_os = "android"))]
    show_receiver: bool,
    #[cfg(not(target_os = "android"))]
    receiver: Option<receiver::Receiver>,
    #[cfg(not(target_os = "android"))]
    receiver_notice: String,
}

#[derive(Default, PartialEq)]
enum View {
    #[default]
    Search,
    Playlists,
}

enum PluginChange {
    Install,
    Enable(usize, bool),
    Remove(usize),
}

impl Rustify {
    #[cfg(not(target_os = "android"))]
    fn receiver_panel(&mut self, ui: &mut egui::Ui) {
        ui.label("Play audio here by selecting Rustify in Spotify on another device on the same network.");
        ui.label("A compatible Spotify Premium account is required.");

        if self.receiver.is_some() {
            ui.label("Receiver running. Use the other Spotify device to select and control playback.");
            if self.receiver.as_ref().is_some_and(receiver::Receiver::audio_key_error) {
                ui.colored_label(
                    ui.visuals().error_fg_color,
                    "Spotify did not supply an audio key. Playback may be unavailable for this account.",
                );
            }
            if ui.button("Stop receiver").clicked() {
                self.receiver = None;
                self.receiver_notice.clear();
            }
        } else if ui.button("Start receiver").clicked() {
            match receiver::Receiver::start(None) {
                Ok(receiver) => {
                    self.receiver = Some(receiver);
                    self.receiver_notice.clear();
                }
                Err(error) => self.receiver_notice = error,
            }
        }
        if !self.receiver_notice.is_empty() {
            ui.colored_label(ui.visuals().error_fg_color, &self.receiver_notice);
        }
    }

    fn plugin_panel(&mut self, ui: &mut egui::Ui) {
        let mut change = None;
        ui.horizontal_wrapped(|ui| {
            if ui.button("Load example").clicked() {
                self.plugin_source = plugins::SAMPLE.into();
            }
            if ui.add_enabled(!self.plugin_source.trim().is_empty(), egui::Button::new("Install plugin")).clicked() {
                change = Some(PluginChange::Install);
            }
        });
        if !self.plugin_notice.is_empty() {
            ui.label(&self.plugin_notice);
        }
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.add(
                egui::TextEdit::multiline(&mut self.plugin_source)
                    .hint_text("Paste a plugin JSON manifest")
                    .desired_rows(6)
                    .char_limit(8 * 1024)
                    .code_editor(),
            );
            ui.separator();
            for (index, item) in self.plugins.items.iter().enumerate() {
                ui.push_id(index, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        let mut enabled = item.enabled;
                        if ui.checkbox(&mut enabled, &item.manifest.name).changed() {
                            change = Some(PluginChange::Enable(index, enabled));
                        }
                        if ui.button("Remove").clicked() {
                            change = Some(PluginChange::Remove(index));
                        }
                    });
                    ui.weak(&item.manifest.id);
                });
            }
        });
        let Some(change) = change else { return };
        let result = match change {
            PluginChange::Install => self.plugins.install(self.plugin_source.trim()).map(|()| {
                self.plugin_source.clear();
                "Plugin installed."
            }),
            PluginChange::Enable(index, enabled) => self.plugins.set_enabled(index, enabled)
                .map(|()| if enabled { "Plugin enabled." } else { "Plugin disabled." }),
            PluginChange::Remove(index) => self.plugins.remove(index).map(|()| "Plugin removed."),
        };
        self.plugin_notice = match result {
            Ok(message) => message.into(),
            Err(error) => error,
        };
    }

    fn plugin_shortcuts(&mut self, ui: &mut egui::Ui) -> Option<Action> {
        if !self.plugins.items.iter().any(|item| item.enabled) {
            return None;
        }
        let mut selected = None;
        ui.menu_button("Plugin shortcuts", |ui| {
            for item in self.plugins.items.iter().filter(|item| item.enabled) {
                ui.push_id(&item.manifest.id, |ui| {
                    ui.menu_button(&item.manifest.name, |ui| {
                        for (index, shortcut) in item.manifest.shortcuts.iter().enumerate() {
                            ui.push_id(index, |ui| {
                                if ui.button(&shortcut.label).clicked() {
                                    selected = Some(shortcut.action.to_action());
                                    ui.close_menu();
                                }
                            });
                        }
                    });
                });
            }
        });
        match &selected {
            Some(Action::Search { query, .. }) => {
                self.query = query.clone();
                self.view = View::Search;
            }
            Some(Action::Inspect(_) | Action::Playlists) => self.view = View::Playlists,
            _ => {}
        }
        selected
    }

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
            if matches!(&action, Action::Status) {
                self.refresh_at = None;
            }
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
                self.seek_ms = playback.progress_ms.unwrap_or_default();
                self.volume_percent = playback.volume_percent.unwrap_or_default();
                self.playback = Some(playback);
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
                self.playback = None;
                self.refresh_at = Some(Instant::now() + Duration::from_secs(1));
                self.devices.clear();
                "Playback transfer accepted. Reload devices to see the active device.".into()
            }
            Ok(Update::Accepted) if signed_in => {
                self.refresh_at = Some(Instant::now());
                "Signed in to Spotify.".into()
            }
            Ok(Update::Accepted) => {
                self.playback = None;
                self.refresh_at = Some(Instant::now() + Duration::from_secs(1));
                "Playback command accepted.".into()
            }
            Err(error) => {
                self.error = true;
                error
            }
        };
    }

    fn playback_controls(&mut self, ui: &mut egui::Ui, action: &mut Option<Action>) {
        let Some(playback) = &self.playback else { return };
        if let Some(item) = &playback.item {
            let state = if playback.playing { "Playing" } else { "Paused" };
            ui.label(format!("{state} · {item}"));
        } else {
            ui.label("No track playing");
        }
        if let Some(device) = &playback.device {
            ui.label(device);
        }
        if let Some((progress, duration)) = playback.progress_ms.zip(playback.duration_ms) {
            ui.label(format!("{} / {}", playback_time(progress), playback_time(duration)));
            if let Some(device_id) = playback.device_id.as_ref().filter(|_| playback.can_seek) {
                ui.horizontal_wrapped(|ui| {
                    ui.add(egui::Slider::new(&mut self.seek_ms, 1..=duration - 1).show_value(false));
                    if ui.button(format!("Seek to {}", playback_time(self.seek_ms))).clicked() {
                        *action = Some(Action::Seek {
                            device_id: device_id.clone(),
                            position_ms: self.seek_ms.clamp(1, duration - 1),
                        });
                    }
                });
            }
        }
        if let Some(device_id) = playback.device_id.as_ref().filter(|_| playback.volume_percent.is_some()) {
            ui.horizontal_wrapped(|ui| {
                ui.add(egui::Slider::new(&mut self.volume_percent, 0..=100).suffix("%"));
                if ui.button("Set volume").clicked() {
                    *action = Some(Action::Volume {
                        device_id: device_id.clone(),
                        percent: self.volume_percent,
                    });
                }
            });
        }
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

fn playback_time(ms: u64) -> String {
    let seconds = ms / 1_000;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

impl eframe::App for Rustify {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.poll();
        #[cfg(not(target_os = "android"))]
        if let Some(receiver) = &mut self.receiver {
            if let Some(message) = receiver.exited() {
                self.receiver = None;
                self.receiver_notice = message;
            } else {
                ctx.request_repaint_after(Duration::from_secs(1));
            }
        }
        let mut action = None;
        let mut sign_out = false;
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.heading("Rustify");
                if ui.button(if self.show_plugins { "Back to Rustify" } else { "Plugins" }).clicked() {
                    self.show_plugins = !self.show_plugins;
                    #[cfg(not(target_os = "android"))]
                    { self.show_receiver = false; }
                }
                #[cfg(not(target_os = "android"))]
                if ui.button(if self.show_receiver { "Back to Rustify" } else { "Connect receiver" }).clicked() {
                    self.show_receiver = !self.show_receiver;
                    self.show_plugins = false;
                }
            });
            #[cfg(not(target_os = "android"))]
            if self.show_receiver {
                self.receiver_panel(ui);
                return;
            }
            if self.show_plugins {
                self.plugin_panel(ui);
                return;
            }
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
                self.playback_controls(ui, &mut action);
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    ui.selectable_value(&mut self.view, View::Search, "Search");
                    ui.selectable_value(&mut self.view, View::Playlists, "Playlists");
                    sign_out = ui.button("Sign out").clicked();
                    if let Some(shortcut) = self.plugin_shortcuts(ui) {
                        action = Some(shortcut);
                    }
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
            *self = Self {
                plugins: std::mem::take(&mut self.plugins),
                plugin_source: std::mem::take(&mut self.plugin_source),
                plugin_notice: std::mem::take(&mut self.plugin_notice),
                #[cfg(not(target_os = "android"))]
                receiver: self.receiver.take(),
                #[cfg(not(target_os = "android"))]
                receiver_notice: std::mem::take(&mut self.receiver_notice),
                ..Self::default()
            };
        } else if let Some(action) = action {
            self.action(ctx, action);
        } else if let Some(refresh_at) = self.refresh_at.filter(|_| self.pending.is_none()) {
            let remaining = refresh_at.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                self.action(ctx, Action::Status);
            } else {
                ctx.request_repaint_after(remaining);
            }
        }
    }
}
