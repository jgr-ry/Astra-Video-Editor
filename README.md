<div align="center">

<img src="docs/readme/hero-en.jpg" alt="Astra Video Editor — edit like a pro, all on your PC" width="100%">

<p><b>English</b> · <a href="README.es.md">Español</a></p>

<a href="https://github.com/jgr-ry/Astra-Video-Editor/releases/latest"><img src="https://img.shields.io/github/v/release/jgr-ry/Astra-Video-Editor?style=for-the-badge&label=release&color=ff3b7a" alt="Latest release"></a>
<a href="https://github.com/jgr-ry/Astra-Video-Editor/releases"><img src="https://img.shields.io/github/downloads/jgr-ry/Astra-Video-Editor/total?style=for-the-badge&label=downloads&color=ff9a3c" alt="downloads"></a>
<a href="LICENSE"><img src="https://img.shields.io/badge/license-free_to_use-34c759?style=for-the-badge" alt="license"></a>
<a href="https://github.com/jgr-ry/Astra-Video-Editor/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/jgr-ry/Astra-Video-Editor/ci.yml?branch=main&style=for-the-badge&label=CI" alt="CI"></a>
<br>
<img src="https://img.shields.io/badge/Windows-10_%7C_11-0078D6?style=flat-square&logo=windows&logoColor=white" alt="Windows 10 | 11">
<img src="https://img.shields.io/badge/Tauri-2-24C8DB?style=flat-square&logo=tauri&logoColor=white" alt="Tauri 2">
<img src="https://img.shields.io/badge/Rust-1.85%2B-000000?style=flat-square&logo=rust&logoColor=white" alt="Rust 1.85+">
<img src="https://img.shields.io/badge/Vue-3-4FC08D?style=flat-square&logo=vuedotjs&logoColor=white" alt="Vue 3">
<img src="https://img.shields.io/badge/FFmpeg-LGPL-007808?style=flat-square&logo=ffmpeg&logoColor=white" alt="FFmpeg LGPL">
<img src="https://img.shields.io/badge/app_in-Spanish-8a7dff?style=flat-square" alt="app in Spanish">

<br><br>

<a href="https://github.com/jgr-ry/Astra-Video-Editor/releases/latest"><img src="https://img.shields.io/badge/Download_for_Windows-0078D6?style=for-the-badge&logo=windows&logoColor=white" alt="Download for Windows" height="44"></a>

<p>
<a href="#highlights">Highlights</a> ·
<a href="#install">Install</a> ·
<a href="#features">Every feature</a> ·
<a href="#privacy">Privacy</a> ·
<a href="#build">Build from source</a> ·
<a href="#contributing">Contributing</a>
</p>

</div>

---

**Astra Video Editor** is a desktop video editor with the tools you expect from a serious one — several tracks, keyframes, colour wheels, chroma key, speed curves — and the ease of a phone app: 59 transitions you drag onto a cut, animated titles and one-click export for YouTube, social media or WhatsApp.

It is **free**, made by [JoseGR](https://github.com/jgr-ry) as part of the Astra family, for **Windows 10 and 11**. No account, no watermark, no telemetry, and it **never changes your original files**. The interface is **in Spanish** for now.

> *What you see in the preview is what you export.*

<a id="highlights"></a>

## ✨ Highlights

<table>
<tr>
<td width="50%" valign="top">
<img src="docs/readme/timeline.jpg" alt="A real timeline">
<h3>🎞️ A real timeline</h3>
Several video and audio tracks, trimming, splitting, ripple and rolling edits, snapping and markers, with <b>undo for everything</b>.
</td>
<td width="50%" valign="top">
<img src="docs/readme/transitions.jpg" alt="59 transitions">
<h3>✨ 59 transitions</h3>
Wipes, shapes, zooms, glitches, light leaks. See them <b>with your own clips</b>, drag one onto the cut, or apply it to every cut at once.
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/readme/titles.jpg" alt="Titles that move">
<h3>🔤 Titles that move</h3>
Ten templates, from lower thirds to credits, with outline, shadow and background, appearing <b>letter by letter or word by word</b>.
</td>
<td width="50%" valign="top">
<img src="docs/readme/color.jpg" alt="Colour with character">
<h3>🎨 Colour with character</h3>
Twelve filters, 3D LUTs, grading wheels for shadows, midtones and highlights, blur and vignette — <b>live in the monitor</b>.
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/readme/keyframes.jpg" alt="Animate anything">
<h3>💠 Animate anything</h3>
<b>Keyframes</b> for position, scale, rotation, opacity and volume, speed curves, entry and exit animations, and Ken Burns.
</td>
<td width="50%" valign="top">
<img src="docs/readme/audio.jpg" alt="Sound, taken care of">
<h3>🎧 Sound, taken care of</h3>
Volume per clip and per track, equaliser presets, crossfades, voice effects, and music that <b>goes down when someone speaks</b>.
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/readme/tools.jpg" alt="The boring part, done">
<h3>🪄 The boring part, done</h3>
Remove silences, normalise loudness, reduce noise, mark the beat of a song or split by scene. <b>All on your PC</b>, undone in one step.
</td>
<td width="50%" valign="top">
<img src="docs/readme/export.jpg" alt="Export in one click">
<h3>🚀 Export in one click</h3>
YouTube, social media, WhatsApp or ProRes, using your <b>graphics card</b> when it can, with the estimated size and a queue.
</td>
</tr>
</table>

<a id="install"></a>

## 📥 Install

1. Download **`Astra.Video.Editor_<version>_x64-setup.exe`** from the [latest release](https://github.com/jgr-ry/Astra-Video-Editor/releases/latest). There is also an `.msi`, handy for installing on several PCs.
2. Open it. The `.exe` installs for your user only, without administrator, and FFmpeg is already included.
3. Create a project (Full HD, 4K, vertical, square…), drag your videos in and start cutting.

> [!NOTE]
> The installer is not code-signed yet, so Windows SmartScreen may warn the first time: choose **More info → Run anyway**.

**Updates:** they install themselves, like in Astra. The app looks for new versions on GitHub at start and every 6 hours, downloads them in the background and installs them when you’re not using the PC, never with unsaved changes or an export running; then it reopens your project. You can turn that off in *Preferencias › Actualizaciones*.

**New to editing?** The [user guide](docs/USER_GUIDE.md) (in Spanish) goes from the first clip to the finished video, and `F1` shows every shortcut.

<a id="features"></a>

## 🧭 Every feature

<details open>
<summary><b>Editing</b></summary>

| What | What it does |
|---|---|
| **Projects** `.astra` | Templates, autosave, recovery after an unexpected close, and safe saving with a backup copy. |
| **Library** | Files or whole folders, collections, favourites, search and filters; missing media is found again if you moved the folder. |
| **Timeline** | Trim, split (`S`), ripple, rolling edit, slip, copy and paste, snapping, lasso, markers, in/out range, and tracks you can lock, hide or mute. |
| **Monitor** | J/K/L, frame by frame, safe areas, full screen and level meter; if a format won’t play it switches to a proxy by itself. |
| **Subtitles** | Import SRT or WebVTT as editable text, export SRT. |
| **Speed** | 0.1× to 16× keeping the pitch, and curves such as montage, hero, bullet or jump. |
| **Frames** | Freeze one, or capture it as PNG. |

</details>

<details>
<summary><b>Picture, effects and sound</b></summary>

| What | What it does |
|---|---|
| **Transitions** | 59: fades, wipes, shapes, motion, zoom and spin, glitch, light leak, film burn… |
| **Composition** | Position, scale, rotation, flip, crop, rectangular and elliptical masks, picture-in-picture and split screen in one click. |
| **Blending and chroma** | Eight blend modes; chroma key for green or blue, with soft edge and spill removal. |
| **Colour** | 12 filters, `.cube` LUTs with intensity, brightness, contrast, saturation, temperature and grading wheels. |
| **Effects and animations** | Shake, glitch, zoom pulse, flicker, float…, plus animated entries and exits. |
| **Titles and backgrounds** | 10 templates, six included typefaces, solid or gradient backgrounds. |
| **Audio** | Up to +12 dB, solo and mute per track, equaliser, crossfades, echo and room, ducking under the voice. |
| **Automatic tools** | Loudness (EBU R128), silences, beats, scene detection, noise reduction and reverse. |

</details>

<details>
<summary><b>Export formats</b></summary>

| Type | Options |
|---|---|
| **Video** | MP4 (H.264 or HEVC), WebM (VP9), MOV (ProRes 422) |
| **Audio only** | M4A, MP3, WAV |
| **Hardware encoding** | NVENC, Quick Sync, AMF and Media Foundation, if your PC has them |
| **Control** | Quality, resolution, only the in/out range, estimated size, free space check, time left, cancel and queue |

</details>

<a id="privacy"></a>

## 🔒 Privacy

- **Your videos stay on your PC.** Everything, automatic tools included, runs locally.
- **No account, no telemetry.** The app goes online only to look for updates in this repository, and you can turn that off.
- **Your originals are never modified**, and an export can’t overwrite one of them.
- An export replaces an existing file only once the new one is complete.

<a id="build"></a>

## 🛠️ Build from source

You need: Windows 10/11 with WebView2, [Rust](https://rustup.rs) 1.85+, [Node.js](https://nodejs.org) 22+, pnpm 10 and FFmpeg.

```powershell
pnpm install
powershell -ExecutionPolicy Bypass -File scripts/fetch-ffmpeg.ps1   # FFmpeg (LGPL) for the app
pnpm app:dev      # the app, with hot reload
pnpm app:build    # NSIS and MSI installers, in target/release/bundle
pnpm test:core    # the Rust core, with real media made by FFmpeg
pnpm test         # interface logic (Vitest)
pnpm test:e2e     # the interface in Chromium with the real core (Playwright)
pnpm typecheck
```

<details>
<summary><b>Project layout</b></summary>

```
crates/astra-core   the core: projects, library, timeline, rendering and tools
src-tauri/          the desktop app (Tauri 2)
src/                the interface (Vue 3 + TypeScript)
e2e/                end-to-end tests with the real core
scripts/            fetching FFmpeg and other utilities
docs/               guide, architecture, project format and licences
```

</details>

Documentation (in Spanish): [user guide](docs/USER_GUIDE.md) · [architecture](docs/ARCHITECTURE.md) · [project format](docs/PROJECT_FORMAT.md) · [third-party licences](docs/LICENSES.md).

To publish a version, raise it in `package.json`, `src-tauri/tauri.conf.json` and `Cargo.toml`, run `pnpm app:build` and attach the installers to a release tagged `vX.Y.Z`.

<a id="contributing"></a>

## 🤝 Contributing

Bug reports and ideas are very welcome: open an [issue](https://github.com/jgr-ry/Astra-Video-Editor/issues) and say which version you use, what you did and what you expected. The source is here to be read, but it is not open source, so please open an issue before writing any code.

If Astra Video Editor is useful to you, a ⭐ on the repository helps others find it.

## 📄 License

© 2026 JoseGR. All rights reserved. Astra Video Editor is **free to install and use**, for personal or professional work; its source code may not be copied or redistributed. See [LICENSE](LICENSE). FFmpeg and the other components keep their own licences: see [docs/LICENSES.md](docs/LICENSES.md).

<div align="center">
<br>
<img src="src-tauri/icons/icon-source.png" width="56" alt="">
<br>
<sub>Made with care by <a href="https://github.com/jgr-ry">JoseGR</a> · Part of the family of <a href="https://github.com/jgr-ry/Astra">Astra</a>. YouTube, WhatsApp and other names belong to their owners; Astra Video Editor is not affiliated with them.</sub>
</div>
