# Third-party programs

The Windows installer includes these programs, unchanged, next to AniStream.
Each keeps its own license. The full text of the GNU GPL version 3 is in
[`licenses/GPL-3.0.txt`](licenses/GPL-3.0.txt) and is installed with the app.

| File | What it is | License | Binary from | Source code |
|---|---|---|---|---|
| `libmpv-2.dll` | mpv player library with FFmpeg, 2026-12-10, commit afd386480c | GPL 3.0 | [shinchiro/mpv-winbuild-cmake 20261210](https://github.com/shinchiro/mpv-winbuild-cmake/releases/tag/20261210) | [mpv](https://github.com/mpv-player/mpv/tree/afd386480c27e8556e9fdef503a9ca82ab754d4f), [build scripts and dependencies](https://github.com/shinchiro/mpv-winbuild-cmake/tree/20261210) |
| `ffprobe.exe` | FFmpeg 9.1, essentials build | GPL 3.0 | [GyanD/codexffmpeg 9.1](https://github.com/GyanD/codexffmpeg/releases/tag/9.1) | [FFmpeg 9.1](https://github.com/FFmpeg/FFmpeg/tree/n9.1), [build details](https://www.gyan.dev/ffmpeg/builds/) |
| `yt-dlp.exe` | yt-dlp 2026.12.12 | Unlicense; the packaged program includes GPL 3.0 code | [yt-dlp 2026.12.12](https://github.com/yt-dlp/yt-dlp/releases/tag/2026.12.12) | [yt-dlp source](https://github.com/yt-dlp/yt-dlp/tree/2026.12.12), [its third-party licenses](https://github.com/yt-dlp/yt-dlp/blob/2026.12.12/THIRD_PARTY_LICENSES.txt) |
| `deno.exe` | Deno 2.9.10 | MIT | [denoland/deno v2.9.10](https://github.com/denoland/deno/releases/tag/v2.9.10) | [Deno source](https://github.com/denoland/deno/tree/v2.9.10) |

If a source link stops working, open an issue and the matching source will be
provided.

The Mac package includes none of these; it uses the copies installed with
Homebrew.

## Deno license

```
MIT License

Copyright 2018-2026 the Deno authors

Permission is hereby granted, free of charge, to any person obtaining a copy of
this software and associated documentation files (the "Software"), to deal in
the Software without restriction, including without limitation the rights to
use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software is furnished to do so,
subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS
FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR
COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER
IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN
CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
```
