use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::spotify::Action;

const MAX_MANIFEST: usize = 8 * 1024;
const MAX_STORE: usize = 256 * 1024;
const MAX_PLUGINS: usize = 24;

pub const SAMPLE: &str = r#"{
  "version": 1,
  "id": "sample.music-shortcuts",
  "name": "Music shortcuts",
  "shortcuts": [
    {
      "label": "Find The Prodigy",
      "action": {"type": "search", "query": "artist:The Prodigy"}
    },
    {"label": "Load my playlists", "action": {"type": "load_playlists"}},
    {"label": "Refresh playback", "action": {"type": "playback_status"}}
  ]
}"#;

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    version: u32,
    pub id: String,
    pub name: String,
    pub shortcuts: Vec<Shortcut>,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shortcut {
    pub label: String,
    pub action: ShortcutAction,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum ShortcutAction {
    Search { query: String },
    OpenPlaylist { id: String },
    LoadPlaylists,
    PlaybackStatus,
    Next,
    Previous,
    Pause,
    Resume,
}

impl ShortcutAction {
    pub fn to_action(&self) -> Action {
        match self {
            Self::Search { query } => Action::Search { query: query.clone(), offset: 0 },
            Self::OpenPlaylist { id } => Action::Inspect(id.clone()),
            Self::LoadPlaylists => Action::Playlists,
            Self::PlaybackStatus => Action::Status,
            Self::Next => Action::Next,
            Self::Previous => Action::Previous,
            Self::Pause => Action::Pause,
            Self::Resume => Action::Resume,
        }
    }
}

impl Manifest {
    fn validate(&self) -> Result<(), String> {
        if self.version != 1 {
            return Err("This plugin needs a different manifest version.".into());
        }
        if self.id.is_empty()
            || self.id.len() > 64
            || !self.id.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'.' | b'-'))
        {
            return Err("Use 1–64 lowercase letters, digits, dots or hyphens for the plugin ID.".into());
        }
        validate_text(&self.name, 64, "Plugin name")?;
        if !(1..=8).contains(&self.shortcuts.len()) {
            return Err("A plugin must contain between 1 and 8 shortcuts.".into());
        }
        for shortcut in &self.shortcuts {
            validate_text(&shortcut.label, 64, "Shortcut label")?;
            match &shortcut.action {
                ShortcutAction::Search { query } => validate_text(query, 250, "Search query")?,
                ShortcutAction::OpenPlaylist { id }
                    if id.is_empty() || id.len() > 64 || !id.bytes().all(|c| c.is_ascii_alphanumeric()) =>
                {
                    return Err("Use the alphanumeric playlist ID from the Spotify link.".into());
                }
                _ => {}
            }
        }
        Ok(())
    }
}

fn validate_text(value: &str, max: usize, label: &str) -> Result<(), String> {
    if value.trim().is_empty() || value.chars().count() > max || value.chars().any(char::is_control) {
        return Err(format!("{label} must be 1–{max} characters without line breaks or control characters."));
    }
    Ok(())
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Installed {
    pub manifest: Manifest,
    pub enabled: bool,
}

#[derive(Default)]
pub struct Store {
    path: Option<PathBuf>,
    pub items: Vec<Installed>,
}

impl Store {
    pub fn open(path: Option<PathBuf>) -> Result<Self, String> {
        let path = path.ok_or("Rustify could not locate its plugin settings directory.")?;
        let items = read_store(&path).map_err(|err| format!("Could not load plugins: {err}"))?;
        Ok(Self { path: Some(path), items })
    }

    pub fn install(&mut self, source: &str) -> Result<(), String> {
        if source.len() > MAX_MANIFEST {
            return Err("Plugin manifests can be at most 8 KB.".into());
        }
        let manifest: Manifest = serde_json::from_str(source).map_err(|err| format!("Invalid plugin JSON: {err}"))?;
        manifest.validate()?;
        if self.items.iter().any(|item| item.manifest.id == manifest.id) {
            return Err("A plugin with this ID is already installed.".into());
        }
        if self.items.len() >= MAX_PLUGINS {
            return Err(format!("Rustify can install up to {MAX_PLUGINS} plugins."));
        }
        let mut items = self.items.clone();
        items.push(Installed { manifest, enabled: true });
        self.save(items)
    }

    pub fn set_enabled(&mut self, index: usize, enabled: bool) -> Result<(), String> {
        let mut items = self.items.clone();
        items[index].enabled = enabled;
        self.save(items)
    }

    pub fn remove(&mut self, index: usize) -> Result<(), String> {
        let mut items = self.items.clone();
        items.remove(index);
        self.save(items)
    }

    fn save(&mut self, items: Vec<Installed>) -> Result<(), String> {
        let path = self.path.as_ref().ok_or("Plugin settings are unavailable.")?;
        let dir = path.parent().expect("plugin settings have a directory");
        let write = || -> io::Result<()> {
            fs::create_dir_all(dir)?;
            let lock = File::options().read(true).write(true).create(true).truncate(false)
                .open(dir.join("plugins.lock"))?;
            lock.lock()?;
            if read_store(path)? != self.items {
                return Err(io::Error::other("plugins changed in another Rustify window. Reopen Rustify to reload them"));
            }
            let bytes = serde_json::to_vec(&items).map_err(io::Error::other)?;
            if bytes.len() > MAX_STORE {
                return Err(io::Error::new(io::ErrorKind::InvalidData, "plugin settings exceed the storage limit"));
            }
            let mut file = tempfile::NamedTempFile::new_in(dir)?;
            file.write_all(&bytes)?;
            file.as_file().sync_all()?;
            file.persist(path)?;
            Ok(())
        };
        write().map_err(|err| format!("Could not save plugins: {err}"))?;
        self.items = items;
        Ok(())
    }
}

fn read_store(path: &Path) -> io::Result<Vec<Installed>> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(err),
    };
    let mut bytes = Vec::new();
    file.take(MAX_STORE as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > MAX_STORE {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "plugin settings exceed the storage limit"));
    }
    let items: Vec<Installed> = serde_json::from_slice(&bytes).map_err(io::Error::other)?;
    if items.len() > MAX_PLUGINS {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "too many installed plugins"));
    }
    let mut ids = std::collections::HashSet::new();
    for item in &items {
        item.manifest.validate().map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
        if !ids.insert(&item.manifest.id) {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "duplicate plugin ID"));
        }
    }
    Ok(items)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugins_persist_install_disable_and_remove() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("plugins.json");
        let mut store = Store::open(Some(path.clone())).unwrap();
        store.install(SAMPLE).unwrap();
        assert!(store.install(SAMPLE).is_err());
        assert!(matches!(
            store.items[0].manifest.shortcuts[0].action.to_action(),
            Action::Search { offset: 0, .. }
        ));
        store.set_enabled(0, false).unwrap();

        let mut reopened = Store::open(Some(path.clone())).unwrap();
        assert!(!reopened.items[0].enabled);
        reopened.remove(0).unwrap();
        assert!(Store::open(Some(path)).unwrap().items.is_empty());
    }

    #[test]
    fn rejects_unsupported_actions_and_path_shaped_ids() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("plugins.json");
        let mut store = Store::open(Some(path.clone())).unwrap();
        assert!(store.install(&SAMPLE.replace("playback_status", "run_program")).is_err());
        assert!(store.install(&SAMPLE.replace("sample.music-shortcuts", "../outside")).is_err());
        assert!(store.install(&SAMPLE.replace("\"version\": 1", "\"version\": 2")).is_err());
        assert!(store.items.is_empty());
        assert!(!path.exists());
    }

    #[test]
    fn failed_save_keeps_in_memory_state() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("plugins.json");
        let mut store = Store::open(Some(path.clone())).unwrap();
        fs::create_dir(&path).unwrap();
        assert!(store.install(SAMPLE).is_err());
        assert!(store.items.is_empty());
    }
}
