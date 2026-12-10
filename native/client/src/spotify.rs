use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    thread,
    time::{Duration, Instant},
};

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use reqwest::{blocking::Client, Method, StatusCode};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use url::Url;

const REDIRECT: &str = "http://127.0.0.1:43821/callback";
const SCOPES: &str = "playlist-read-private playlist-read-collaborative user-read-playback-state user-modify-playback-state";
const SEARCH_RESULT_LIMIT: u32 = 1000;
const SEARCH_PAGE_SIZE: u32 = 10;

type Result<T> = std::result::Result<T, String>;

pub struct Login {
    listener: TcpListener,
    verifier: String,
    state: String,
    client_id: String,
    pub url: Url,
}

fn random_string() -> Result<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|err| err.to_string())?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

fn callback_code(path: &str, state: &str) -> Option<Result<String>> {
    let url = Url::parse(&format!("http://127.0.0.1{path}")).ok()?;
    if url.path() != "/callback" || !url.query_pairs().any(|(k, v)| k == "state" && v == state) {
        return None;
    }
    if url.query_pairs().any(|(k, _)| k == "error") {
        return Some(Err("Spotify authorization was declined.".into()));
    }
    Some(
        url.query_pairs()
            .find(|(k, v)| k == "code" && !v.is_empty())
            .map(|(_, v)| v.into_owned())
            .ok_or_else(|| "Spotify returned no authorization code.".into()),
    )
}

impl Login {
    pub fn new(client_id: String) -> Result<Self> {
        let listener = TcpListener::bind(("127.0.0.1", 43821))
            .map_err(|err| format!("Cannot start local sign-in callback: {err}"))?;
        listener.set_nonblocking(true).map_err(|err| err.to_string())?;
        let verifier = random_string()?;
        let state = random_string()?;
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        let mut url = Url::parse("https://accounts.spotify.com/authorize").expect("constant URL");
        url.query_pairs_mut().extend_pairs([
            ("client_id", client_id.as_str()),
            ("response_type", "code"),
            ("redirect_uri", REDIRECT),
            ("code_challenge_method", "S256"),
            ("code_challenge", challenge.as_str()),
            ("scope", SCOPES),
            ("state", state.as_str()),
        ]);
        Ok(Self { listener, verifier, state, client_id, url })
    }

    pub fn finish(self) -> Result<Session> {
        let deadline = Instant::now() + Duration::from_secs(180);
        let code = loop {
            if Instant::now() >= deadline {
                return Err("Spotify sign-in timed out. Try signing in again.".into());
            }
            let mut stream = match self.listener.accept() {
                Ok((stream, _)) => stream,
                Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(100));
                    continue;
                }
                Err(err) => return Err(err.to_string()),
            };
            if stream.set_read_timeout(Some(Duration::from_secs(2))).is_err()
                || stream.set_write_timeout(Some(Duration::from_secs(2))).is_err()
            {
                continue;
            }
            let mut line = Vec::new();
            {
                use std::io::Read;
                let mut reader = BufReader::new(&mut stream).take(8192);
                if reader.read_until(b'\n', &mut line).is_err() {
                    continue;
                }
            }
            let request = std::str::from_utf8(&line).unwrap_or_default();
            let mut fields = request.split_ascii_whitespace();
            let result = match (fields.next(), fields.next()) {
                (Some("GET"), Some(path)) if path.starts_with('/') => callback_code(path, &self.state),
                _ => None,
            };
            let (status, body) = match &result {
                Some(Ok(_)) => ("200 OK", "Spotify responded. Return to Rustify to finish signing in."),
                Some(Err(_)) => ("200 OK", "Sign-in was declined. Return to Rustify."),
                None => ("400 Bad Request", "Invalid Spotify callback."),
            };
            let _ = write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            if let Some(result) = result {
                break result?;
            }
        };
        let http = Client::builder()
            .timeout(Duration::from_secs(15))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|err| err.to_string())?;
        let token = token_request(&http, &[
            ("grant_type", "authorization_code"),
            ("client_id", &self.client_id),
            ("code", &code),
            ("redirect_uri", REDIRECT),
            ("code_verifier", &self.verifier),
        ])?;
        let expires = Instant::now() + Duration::from_secs(token.expires_in.saturating_sub(30));
        let refresh = token.refresh_token.ok_or("Spotify returned no refresh token.")?;
        Ok(Session { http, client_id: self.client_id, access: token.access_token, refresh, expires })
    }
}

pub struct Session {
    http: Client,
    client_id: String,
    access: String,
    refresh: String,
    expires: Instant,
}

#[derive(Deserialize)]
struct Token {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: u64,
}

fn token_request(http: &Client, fields: &[(&str, &str)]) -> Result<Token> {
    let response = http.post("https://accounts.spotify.com/api/token")
        .form(fields)
        .send()
        .map_err(|err| err.to_string())?;
    if !response.status().is_success() {
        return Err(format!("Spotify sign-in failed ({}). Check app access or sign in again.", response.status()));
    }
    response.json().map_err(|err| format!("Invalid Spotify token response: {err}"))
}

pub enum Action {
    Search { query: String, offset: u32 },
    Playlists,
    Inspect(String),
    Status,
    Devices,
    Transfer(String),
    Seek { device_id: String, position_ms: u64 },
    Volume { device_id: String, percent: u8 },
    Previous,
    Next,
    Pause,
    Resume,
    Track(String),
    Playlist(String),
}

#[derive(Default)]
pub struct Track {
    pub name: String,
    pub artists: String,
    pub uri: String,
}

#[derive(Default)]
pub struct Playlist {
    pub name: String,
    pub id: String,
}

pub struct Device {
    pub id: Option<String>,
    pub name: String,
    pub active: bool,
}

pub struct SearchPage {
    pub query: String,
    pub offset: u32,
    pub next_offset: Option<u32>,
    pub tracks: Vec<Track>,
}

pub struct Playback {
    pub device: Option<String>,
    pub device_id: Option<String>,
    pub item: Option<String>,
    pub playing: bool,
    pub progress_ms: Option<u64>,
    pub duration_ms: Option<u64>,
    pub can_seek: bool,
    pub volume_percent: Option<u8>,
}

pub enum Update {
    Search(SearchPage),
    Playlists(Vec<Playlist>),
    Tracks(Vec<Track>),
    Playback(Playback),
    Devices(Vec<Device>),
    Transferred,
    Accepted,
}

fn track(value: &Value) -> Option<Track> {
    let uri = value["uri"].as_str()?.strip_prefix("spotify:track:")?;
    let name = value["name"].as_str()?.to_owned();
    let artists = value["artists"].as_array().into_iter().flatten()
        .filter_map(|artist| artist["name"].as_str())
        .collect::<Vec<_>>()
        .join(", ");
    Some(Track { name, artists, uri: format!("spotify:track:{uri}") })
}

fn device(value: &Value) -> Option<Device> {
    let id = value["id"]
        .as_str()
        .filter(|id| !id.is_empty() && value["is_restricted"].as_bool() == Some(false))
        .map(str::to_owned);
    Some(Device {
        id,
        name: value["name"].as_str()?.to_owned(),
        active: value["is_active"].as_bool().unwrap_or(false),
    })
}

fn playback(value: &Value) -> Playback {
    let device = &value["device"];
    let item = &value["item"];
    let controls_available = device["is_restricted"].as_bool() != Some(true);
    let duration_ms = item["duration_ms"].as_u64().filter(|&ms| ms > 1);
    let progress_ms = duration_ms.zip(value["progress_ms"].as_u64())
        .map(|(duration, progress)| progress.min(duration));
    let can_seek = controls_available
        && value["actions"]["seeking"].as_bool() != Some(true)
        && value["actions"]["disallows"]["seeking"].as_bool() != Some(true);
    let volume_percent = device["volume_percent"].as_u64()
        .filter(|&value| value <= 100 && controls_available && device["supports_volume"].as_bool() == Some(true))
        .map(|value| value as u8);

    Playback {
        device: device["name"].as_str().map(str::to_owned),
        device_id: device["id"].as_str().filter(|id| !id.is_empty()).map(str::to_owned),
        item: item["name"].as_str().map(str::to_owned),
        playing: value["is_playing"].as_bool().unwrap_or(false),
        progress_ms,
        duration_ms,
        can_seek,
        volume_percent,
    }
}

fn search_page(response: &Value, query: String, offset: u32) -> Result<SearchPage> {
    let page = &response["tracks"];
    let items = page["items"].as_array().ok_or("Spotify returned no search results page.")?;
    let next_offset = offset.saturating_add(items.len() as u32);
    Ok(SearchPage {
        query,
        offset,
        next_offset: (page["next"].is_string() && !items.is_empty() && next_offset < SEARCH_RESULT_LIMIT)
            .then_some(next_offset),
        tracks: items.iter().filter_map(track).collect(),
    })
}

impl Session {
    fn refresh(&mut self) -> Result<()> {
        let token = token_request(&self.http, &[
            ("grant_type", "refresh_token"),
            ("client_id", &self.client_id),
            ("refresh_token", &self.refresh),
        ])?;
        self.access = token.access_token;
        if let Some(refresh) = token.refresh_token {
            self.refresh = refresh;
        }
        self.expires = Instant::now() + Duration::from_secs(token.expires_in.saturating_sub(30));
        Ok(())
    }

    fn request(&mut self, method: Method, path: &str, query: &[(&str, &str)], body: Option<Value>) -> Result<Value> {
        if Instant::now() >= self.expires {
            self.refresh()?;
        }
        let send = |http: &Client, access: &str| {
            let mut request = http.request(method.clone(), format!("https://api.spotify.com/v1/{path}"))
                .bearer_auth(access)
                .query(query);
            if let Some(body) = &body {
                request = request.json(body);
            }
            request.send().map_err(|err| err.to_string())
        };
        let mut response = send(&self.http, &self.access)?;
        if response.status() == StatusCode::UNAUTHORIZED {
            self.refresh()?;
            response = send(&self.http, &self.access)?;
        }
        match response.status() {
            StatusCode::NO_CONTENT | StatusCode::ACCEPTED => Ok(Value::Null),
            StatusCode::TOO_MANY_REQUESTS => {
                let seconds = response.headers().get("retry-after").and_then(|v| v.to_str().ok()).unwrap_or("a few");
                Err(format!("Spotify rate limit reached. Retry in {seconds} seconds."))
            }
            StatusCode::FORBIDDEN => Err("Spotify denied access. Check your account, app permissions and device.".into()),
            StatusCode::NOT_FOUND if path.starts_with("me/player") =>
                Err("Spotify could not find an active device. Open Spotify and start playback on a device.".into()),
            status if !status.is_success() => Err(format!("Spotify request failed ({status}).")),
            _ => response.json().map_err(|err| format!("Invalid Spotify response: {err}")),
        }
    }

    pub fn run(&mut self, action: Action) -> Result<Update> {
        match action {
            Action::Search { query, offset } => {
                if query.chars().count() > 250 {
                    return Err("Search queries can have at most 250 characters.".into());
                }
                let limit = (SEARCH_RESULT_LIMIT - offset).min(SEARCH_PAGE_SIZE);
                let response = self.request(
                    Method::GET,
                    "search",
                    &[("q", &query), ("type", "track"), ("limit", &limit.to_string()), ("offset", &offset.to_string())],
                    None,
                )?;
                Ok(Update::Search(search_page(&response, query, offset)?))
            }
            Action::Playlists => {
                let items = self.collection("me/playlists")?;
                Ok(Update::Playlists(items.iter().filter_map(|item| {
                    Some(Playlist { name: item["name"].as_str()?.into(), id: item["id"].as_str()?.into() })
                }).collect()))
            }
            Action::Inspect(id) => {
                let items = self.collection(&format!("playlists/{id}/items"))?;
                Ok(Update::Tracks(items.iter().filter_map(|entry| {
                    track(&entry["item"]).or_else(|| track(&entry["track"]))
                }).collect()))
            }
            Action::Status => {
                let response = self.request(Method::GET, "me/player", &[], None)?;
                Ok(Update::Playback(playback(&response)))
            }
            Action::Seek { device_id, position_ms } => {
                self.request(
                    Method::PUT,
                    "me/player/seek",
                    &[("device_id", &device_id), ("position_ms", &position_ms.to_string())],
                    None,
                )?;
                Ok(Update::Accepted)
            }
            Action::Volume { device_id, percent } => {
                self.request(
                    Method::PUT,
                    "me/player/volume",
                    &[("device_id", &device_id), ("volume_percent", &percent.to_string())],
                    None,
                )?;
                Ok(Update::Accepted)
            }
            Action::Devices => {
                let response = self.request(Method::GET, "me/player/devices", &[], None)?;
                let devices = response["devices"].as_array().ok_or("Spotify returned no device list.")?;
                Ok(Update::Devices(devices.iter().filter_map(device).collect()))
            }
            Action::Transfer(id) => {
                self.request(Method::PUT, "me/player", &[], Some(json!({"device_ids": [id], "play": false})))?;
                Ok(Update::Transferred)
            }
            Action::Previous => self.command(Method::POST, "previous", None),
            Action::Next => self.command(Method::POST, "next", None),
            Action::Pause => self.command(Method::PUT, "pause", None),
            Action::Resume => self.command(Method::PUT, "play", None),
            Action::Track(uri) => self.command(Method::PUT, "play", Some(json!({"uris": [uri]}))),
            Action::Playlist(id) => self.command(Method::PUT, "play", Some(json!({"context_uri": format!("spotify:playlist:{id}")}))),
        }
    }

    fn collection(&mut self, path: &str) -> Result<Vec<Value>> {
        let mut items = Vec::new();
        let mut offset = 0;
        loop {
            let page = self.request(Method::GET, path, &[("limit", "50"), ("offset", &offset.to_string())], None)?;
            let entries = page["items"].as_array().ok_or("Spotify returned no collection.")?;
            items.extend(entries.iter().cloned());
            if page["next"].is_null() || entries.is_empty() {
                return Ok(items);
            }
            offset += entries.len();
        }
    }

    fn command(&mut self, method: Method, action: &str, body: Option<Value>) -> Result<Update> {
        self.request(method, &format!("me/player/{action}"), &[], body)?;
        Ok(Update::Accepted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requires_callback_path_and_matching_state() {
        assert!(callback_code("/callback?code=abc&state=other", "expected").is_none());
        assert!(callback_code("/wrong?code=abc&state=expected", "expected").is_none());
        assert_eq!(
            callback_code("/callback?code=abc%2Bdef&state=expected", "expected"),
            Some(Ok("abc+def".into()))
        );
        assert!(matches!(callback_code("/callback?error=access_denied&state=expected", "expected"), Some(Err(_))));
    }

    #[test]
    fn playback_respects_device_capabilities_and_seek_restrictions() {
        let mut response = json!({
            "device": {"id": "speaker", "supports_volume": true, "volume_percent": 0},
            "item": {"name": "Song", "duration_ms": 1000},
            "progress_ms": 1100,
            "actions": {"disallows": {"seeking": true}}
        });
        let status = playback(&response);
        assert_eq!(status.progress_ms, Some(1000));
        assert_eq!(status.volume_percent, Some(0));
        assert!(!status.can_seek);

        response["actions"] = json!({});
        assert!(playback(&response).can_seek);
        response["device"]["is_restricted"] = json!(true);
        let status = playback(&response);
        assert!(status.volume_percent.is_none());
        assert!(!status.can_seek);

        let status = playback(&Value::Null);
        assert!(status.device_id.is_none());
        assert!(status.progress_ms.is_none());
    }

    #[test]
    fn only_addressable_unrestricted_devices_can_receive_playback() {
        let available = json!({"id": "speaker", "name": "Speaker", "is_active": true, "is_restricted": false});
        let restricted = json!({"id": "phone", "name": "Phone", "is_restricted": true});
        let anonymous = json!({"id": null, "name": "Laptop", "is_restricted": false});
        let speaker = device(&available).unwrap();
        assert_eq!(speaker.id.as_deref(), Some("speaker"));
        assert!(speaker.active);
        assert!(device(&restricted).unwrap().id.is_none());
        assert!(device(&anonymous).unwrap().id.is_none());
    }

    #[test]
    fn search_continuation_counts_entries_that_cannot_be_played() {
        let response = json!({"tracks": {"items": [null, {"uri": "spotify:track:123", "name": "Song"}], "next": "next"}});
        let page = search_page(&response, "test".into(), 10).unwrap();
        assert_eq!(page.tracks.len(), 1);
        assert_eq!(page.next_offset, Some(12));
        assert_eq!(search_page(&response, "test".into(), 998).unwrap().next_offset, None);
        assert!(search_page(&Value::Null, "test".into(), 0).is_err());
    }

    #[test]
    fn ignores_unavailable_items_and_episodes() {
        assert!(track(&Value::Null).is_none());
        assert!(track(&json!({"uri": "spotify:episode:123", "name": "Episode"})).is_none());
        let value = json!({"uri": "spotify:track:123", "name": "Song", "artists": [{"name": "Artist"}]});
        assert_eq!(track(&value).unwrap().artists, "Artist");
    }
}
