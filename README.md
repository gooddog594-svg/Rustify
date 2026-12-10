# Rustify

The standalone native Rust client for Windows, Linux and Android lives in [`native/client`](native/client). See the [native build and sign-in instructions](native/README.md). The notes below describe the earlier Tauri prototype.

A Tauri 2 desktop Spotify Connect controller with a Rust backend and vanilla JavaScript frontend.

## Run
Install Rust stable, Node.js and Tauri 2 platform prerequisites (https://v2.tauri.app/start/prerequisites/). From this folder run `npm install` then `npm run dev`.
Create a Spotify developer application if eligible, register `http://127.0.0.1:43821/callback` as its redirect URI, and enter its Client ID in Connect Spotify. No client secret is required. Your account must be permitted by the app's Spotify access settings. Playback requires an eligible Spotify Premium account and an active Spotify Connect device. This client does not stream audio itself.

## Plugins
Three bundled, declarative UI extensions can be enabled or disabled and persist locally. No remote marketplace, third-party executable plugins, or WASM runtime is included. The UI works without connecting for the plugin store. OAuth access and refresh tokens are kept in memory. Access tokens refresh automatically during use; reconnect after restarting. Library shows the first page of playlists. No affiliation with Spotify.

## Status
Prototype source, not a signed installer. Rust compilation and live Spotify authentication have not been verified in the authoring environment. Platform dependencies and Spotify API eligibility may affect operation.

## Music services
Spotify is the only implemented provider. Music Services lists connection status and supports disconnecting locally. Apple Music and local music are placeholders, not integrations. The Rust `music` command dispatches by provider ID; future providers need their own authentication, API adapter and response normalization. Disconnect clears the local session, not Spotify account permissions.

## v0.3: cross-platform packaging and direct audio
The Radio / Streams page plays authorised direct HTTPS audio URLs through the system WebView audio engine (codec support varies). Spotify remains Connect remote playback, not native Spotify streaming. Android Spotify OAuth loopback and external browser return are experimental and untested; background playback is not implemented.

GitHub Actions: put the contents of this directory at the root of a repository, open Actions > Build Rustify > Run workflow. If successful, download the Windows NSIS EXE, Linux DEB/AppImage and Android debug APK from the run artifacts. Android release signing is not configured. The workflow has not been executed in this environment.

## v0.4 experimental playback
Connect again to grant streaming scopes, then open Music Services and select Enable Spotify streaming on this device. The official Web Playback SDK requires Premium, eligible developer access, a supported browser engine and DRM support. Tauri webviews are not guaranteed to support it; Spotify Connect remains the fallback. The official SDK script runs in the app webview and receives the access token; review this trust boundary before distribution. Minimize (do not close) the desktop window to keep playback running. Global desktop shortcuts: Ctrl+Shift+Right/Left/Space. Registration may fail on some Linux compositors or when reserved. Inside the app, [ selects the previous song, ] selects the next song, and Space toggles playback outside text fields and controls. Existing modified global shortcuts are retained to avoid intercepting bracket typing in other applications. Media Session handlers are best effort. Android foreground-service playback, lock-screen reliability, and native Spotify streaming are not implemented. No installers were built or live Spotify/Rust tests run for this release.

## v0.6 global brackets
On desktop, [ and ] are registered globally by default, including when minimized. Disable in Music Services to restore normal typing. OS registration may fail or be unsupported (especially Wayland); Ctrl+Shift shortcuts remain. Android global shortcuts are not supported. Native build and playback have not been verified.

## Android builds
The current Android workflow builds from `rustify-v0.6.zip`; changes to standalone source files do not automatically enter the APK.
