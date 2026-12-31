<p align="center"><img src="app/src/assets/logo.svg" width="128" alt="AniStream logo"></p>

<h1 align="center">AniStream</h1>

<p align="center">A desktop app for movies, series and live TV, with a built-in player.<br>
Created by <a href="https://github.com/MajorAbdullah">Syed Abdullah Shah</a>.</p>

<p align="center"><a href="https://github.com/MajorAbdullah/AniStream/releases/latest"><b>Download for Mac or Windows</b></a></p>

![Home screen](docs/screenshots/home.jpg)

![Live TV](docs/screenshots/live-tv.jpg)

## Features

**Find something to watch**

- Home feed with a featured banner, plus Movies and TV Shows pages
- Search with suggestions, across MovieBox, 4KHDHub, Dramachi, BDIX, YouTube and Stremio addons (switch sources on or off in Settings)
- Details page with rating, cast, seasons and episodes, and audio versions
- Watch history and favourites

**Watch**

- Built-in player based on mpv, with seeking, volume, fullscreen, subtitles and audio tracks
- Or play in an external player such as IINA or VLC
- Source lists labelled with the real picture size, not the advertised one
- Full running time shown from the start
- Keyboard controls: Space to pause, arrows to seek and change volume, F for fullscreen, M to mute

**Live TV**

- Add your own M3U playlists, by link or file
- Categories, search and tabs for each playlist
- "Check channels" hides the ones that no longer work
- Live movies: join a movie that is already playing on a schedule

**More**

- Downloads with pause, resume and a folder of your choice
- Watch party: watch together using a room code
- Stremio addon manager
- On a Mac built from source, update from Settings

## Install

No playlists or content are included.

### Mac (Apple Silicon)

1. Install what the app uses, with [Homebrew](https://brew.sh):

```bash
brew install mpv ffmpeg yt-dlp deno
```

2. Download the `.dmg` from [Releases](https://github.com/MajorAbdullah/AniStream/releases/latest) and drag AniStream into Applications.
3. The app is not notarized by Apple, so the first time macOS blocks it: open **System Settings → Privacy & Security** and choose **Open Anyway**.

### Windows 10 or 11 (64-bit)

Download the `setup.exe` from [Releases](https://github.com/MajorAbdullah/AniStream/releases/latest) and run it. It is not signed, so if Windows warns you, choose **More info → Run anyway**. Everything it needs is included.

The Windows build is new and has had little testing. Please [report problems](https://github.com/MajorAbdullah/AniStream/issues).

## Build from source

You need Rust, Node.js and mpv:

```bash
brew install rust node mpv
```

```bash
cd app && npm install && npm run tauri build -- --bundles app
```

The app is written to `target/release/bundle/macos/AniStream.app`. To update from
Settings, keep the source folder and add two remotes:

```bash
git remote add upstream https://github.com/mesamirh/MovieBox-TUI
git remote add gui https://github.com/BibhasAdh/MovieBox-Gui
```

To build the Windows installer on a Mac, see
[`scripts/build-windows-on-mac.sh`](scripts/build-windows-on-mac.sh).

## Contributing

Help is welcome, especially testing on Windows. See [CONTRIBUTING.md](CONTRIBUTING.md).

## A note on content

AniStream hosts no content. It plays links from third-party sources and from
playlists you add. You are responsible for having the right to watch them.

## Special thanks

A special thanks to [BibhasAdh](https://github.com/BibhasAdh), who built
[MovieBox-Gui](https://github.com/BibhasAdh/MovieBox-Gui), the desktop app that
AniStream is built on. The interface, the built-in player and the Windows
installer setup all started there.

## Credits and license

- AniStream: [Syed Abdullah Shah](https://github.com/MajorAbdullah)
- [MovieBox-Gui](https://github.com/BibhasAdh/MovieBox-Gui) by BibhasAdh: the desktop app
- [MovieBox-TUI](https://github.com/mesamirh/MovieBox-TUI) by mesamirh and contributors: the sources and playback core underneath

The contributor list on GitHub includes the authors of those two projects,
because their history is part of this one.

Licensed under [MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE). Programs
bundled in the Windows installer have their own licenses: see
[THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
