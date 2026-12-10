# Rustify native

Rustify has a standalone Rust graphical client in `native/client`. It uses egui for the interface and Spotify's Web API for track search, playlists and playback controls. Open Spotify on an eligible Premium account on the device you want to control. In Rustify, use **Load devices** to list available Spotify Connect devices and **Playback devices** to transfer playback. Search supports loading additional results. The playback panel shows the current track and position, and offers seeking and volume on supported devices. Use **Refresh playback** to pick up changes made in another Spotify app.

## Desktop Connect receiver

Open **Connect receiver → Start receiver** and select **Rustify** in Spotify on another device on the same network. Use the Windows ZIP or Linux AppImage, which bundles Librespot next to the graphical app. The receiver runs only after you start it and stops when you close Rustify normally or choose **Stop receiver**. A compatible Premium account is required. Only an explicit error from the upstream audio-key request is reported as an audio-key error.

**Client ID requirement.** Connect discovery asks the user for no developer credentials. The bundled Librespot engine still uses its own Spotify client identifiers internally when requesting client tokens. This mode therefore does not meet a zero-client-ID requirement. Spotify’s supported Web API authorization also requires a registered Client ID. [Librespot session configuration](https://github.com/librespot-org/librespot/blob/v0.8.0/core/src/config.rs) · [Spotify authorization](https://developer.spotify.com/documentation/web-api/tutorials/code-pkce-flow)

Receiver playback currently uses controls and browsing on the paired device. The existing Web API controls, metadata, independent search and playlists require Rustify's registered Spotify app. ncspot also uses OAuth application identifiers, so its authentication is not a zero-registration solution. Receiver credentials stay in memory. Librespot can save a reusable session in a JSON cache, but Rustify keeps that option off pending secure storage and real-account reconnect testing.

Android keeps its existing native controller and plugin interface. An Android receiver needs an in-process Librespot integration, Android audio focus, multicast handling and device testing. The desktop helper is not shipped inside the APK.

## Spotify sign-in

The build maintainer registers a Spotify app and adds `http://127.0.0.1:43821/callback` as a redirect URI. Set the repository Actions variable `RUSTIFY_SPOTIFY_CLIENT_ID` to the application's public client ID. For local builds, set the environment variable of the same name before compiling. People using a configured build sign in through their browser. Development Mode accounts must be permitted in the Spotify app dashboard. Spotify can restrict playlist contents to playlists users own or collaborate on.

OAuth tokens are kept in memory. Sign in again after closing Rustify.

## Plugins

Open **Plugins** to load the example or paste a version 1 JSON manifest, then choose **Install plugin**. Use the checkbox to enable or disable an installed plugin, or use **Remove** to uninstall it. After signing in, use **Plugin shortcuts** to run actions from enabled plugins. Rustify saves installed plugins and their enabled state on the device.

```json
{
  "version": 1,
  "id": "example.music",
  "name": "Music shortcuts",
  "shortcuts": [
    {"label": "Find The Prodigy", "action": {"type": "search", "query": "artist:The Prodigy"}},
    {"label": "Refresh player", "action": {"type": "playback_status"}}
  ]
}
```

Supported actions are `search` with a `query`, `open_playlist` with a Spotify playlist `id`, `load_playlists`, `playback_status`, `next`, `previous`, `pause` and `resume`. Each plugin can define up to eight shortcuts. The manifest describes buttons and their actions. Rustify runs those actions through its existing Spotify session when you click a shortcut.

## Build and test

Run `cargo test --manifest-path native/client/Cargo.toml` for unit tests and `cargo run --manifest-path native/client/Cargo.toml` for the desktop GUI. The **Rustify native client** workflow builds the Windows EXE, Linux AppImage and ARM64 Android debug APK from this source. The desktop jobs test GUI startup and Android verifies the APK signature. Live sign-in and playback require a configured app and Spotify account.

The existing `native/Cargo.toml` launcher and the **Native foundation** workflow package the separate [Spotify Connect receiver](receiver/README.md).
