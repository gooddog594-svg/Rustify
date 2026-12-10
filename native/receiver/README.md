# Rustify Connect receiver

The Windows and Linux receiver launches upstream librespot 0.8.0 in local discovery mode. Select **Rustify** from Spotify's device picker on another device on the same network. The receiver uses that Spotify Connect session for playback and requires a compatible Premium account. Rustify does not require a developer account, a client ID entry, or a Spotify desktop installation on the receiver computer. Existing `LIBRESPOT_*` environment overrides are ignored, and audio and credential caching are disabled.

The compact packages omit the GUI and build the pinned engine with symbol stripping and thin link-time optimization. The receiver asks for no user-supplied developer credentials. Librespot still uses Spotify client identifiers internally.

This is a separate receiver preview. In this mode, browse and control playback from the Spotify device used to connect. The existing graphical Rustify app, including on Android, still requires a registered Spotify app for its supported Web API login, search, playlists and controls. Android receiver audio, background service and discovery have yet to be implemented and tested. Librespot is an unofficial implementation and currently reports a Spotify-side audio key compatibility limit affecting some accounts.

## Archive inspection

The local Downloads copy named `Spotify.zip` contained 890 file entries and 521,490,627 uncompressed bytes. The supplied attachment could not be independently materialized to compare the two copies. The inventory included `libcef.dll` (294,325,632 bytes), `Spotify.dll` (47,152,512 bytes), Chromium resource packs, a V8 snapshot, ICU data, and JavaScript/CSS under `Apps/xpui`. It also included third-party modifications under the UI directory, so the archive is a reference for the local installation. The inspection used directory metadata and did not execute archived binaries or read potentially private data. No archive components are redistributed. The native Rust app and receiver use their own interface and upstream open-source engine.

## Upstream choices

- [Librespot](https://github.com/librespot-org/librespot) provides discovery and audio output with the existing Rodio build. Its license accompanies packaged builds.
- [ncspot](https://github.com/hrkfdn/ncspot) demonstrates a small Rust client with search and playlist handling. Its OAuth setup uses application identifiers specific to that project and is unsuitable as an identity for Rustify.
- [Raspotify](https://github.com/dtcooper/raspotify) demonstrates a discovery-first receiver and cache configuration. A permanently running Linux service is unnecessary for Rustify’s foreground receiver.

## Verification

CI sends a loopback Spotify Connect discovery request to the packaged receiver, verifies the advertised device name, and records time to the first successful response plus idle process-tree RSS and CPU over five seconds. Shared memory can be counted in more than one process. These runner measurements cover the receiver waiting for a connection. They do not cover the graphical app, account pairing, audio playback or Android runtime performance.
