# Contributing to AniStream

Bug reports, ideas and pull requests are welcome.

## Report a problem or suggest something

[Open an issue](https://github.com/MajorAbdullah/AniStream/issues/new/choose).
Say what you did, what you expected, what happened, and your system (Mac or
Windows, and version). A screenshot helps.

## Change the code

1. Fork this repository and clone your fork.
2. Create a branch: `git checkout -b fix/short-description`.
3. Install Rust, Node.js and mpv, then run the app:

```bash
cd app && npm install && npm run tauri dev
```

4. Check your change before sending it:

```bash
cargo test --workspace
```

```bash
cd app && npm run check
```

5. Push your branch and open a pull request against `main`. Keep it to one
   change, and say how you tested it.

`main` is protected: changes go in through a pull request and need the
maintainer's approval.

## Where things are

| Folder | What is in it |
|---|---|
| `app/src` | The interface (Svelte) |
| `app/src-tauri/src` | The desktop side: player, live TV, updates (Rust) |
| `src` | The sources and playback core, shared with MovieBox-TUI |

Fixes to `src` are often worth sending to
[MovieBox-TUI](https://github.com/mesamirh/MovieBox-TUI) as well, so both benefit.

## Help that is wanted

- Testing on Windows
- An Android and Android TV version
- Linux packaging

## Rules

- Do not add playlists, channel links or copyrighted content to the repository.
- Do not commit passwords, tokens or keys.
- Be respectful to other contributors.

By contributing you agree that your work is licensed under MIT or Apache 2.0,
like the rest of the project.
