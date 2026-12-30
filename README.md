<p align="center"><img src="app/src/assets/logo.svg" width="128" alt="AniStream logo"></p>

# AniStream

A desktop app for movies, series and live TV, with a built-in player.

## Features

- Browse and search movies and series, with watch history and favourites
- Play inside the app, or in IINA or VLC
- Live TV from your own M3U playlists, with categories, search and a check that hides dead channels
- Source lists labelled with the real picture size
- On macOS, updates from Settings

## Status

Used and tested on macOS (Apple Silicon). Windows comes next.

## Build on macOS

You need Rust, Node.js and mpv:

```bash
brew install rust node mpv
```

```bash
cd app && npm install && npm run tauri build -- --bundles app
```

The app is written to `target/release/bundle/macos/AniStream.app`. Keep the
source folder if you want to update from Settings; that also needs two remotes:

```bash
git remote add upstream https://github.com/mesamirh/MovieBox-TUI
git remote add gui https://github.com/BibhasAdh/MovieBox-Gui
```

## A note on content

AniStream hosts no content. It plays links from third-party sources and from
playlists you add. You are responsible for having the right to watch them.

## Special thanks

A special thanks to [BibhasAdh](https://github.com/BibhasAdh), who built
[MovieBox-Gui](https://github.com/BibhasAdh/MovieBox-Gui), the desktop app that
AniStream is built on. The interface, the built-in player and the Windows
installer setup all started there.

## Credits and license

- [MovieBox-Gui](https://github.com/BibhasAdh/MovieBox-Gui) by BibhasAdh: the desktop app
- [MovieBox-TUI](https://github.com/mesamirh/MovieBox-TUI) by mesamirh and contributors: the sources and playback core underneath

Licensed under [MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE).
