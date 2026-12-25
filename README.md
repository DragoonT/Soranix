<div align="center">

<img src="https://raw.githubusercontent.com/mixooo/Soranix/main/docs/screenshots/banner.png" alt="Soranix" width="100%">

# Soranix (Rust) BETA

**[Download for Windows and Linux](https://github.com/mixooo/Soranix/releases/tag/rust-v1.0.351)** · **[Guide](docs/GUIDE.md)** · **[Discord](https://discord.gg/NGJ5wzVEd5)** · **[Soranix (Electron)](https://github.com/mixooo/Soranix/tree/main)**

</div>

> **There are two Soranix.** This page is about the new one, written in Rust. New features come here. It is a **beta**: expect bugs. The older one is [Soranix (Electron)](https://github.com/mixooo/Soranix/tree/main), on the branch `main`.
>
> | | Soranix (Rust) | Soranix (Electron) |
> |---|---|---|
> | State | **BETA.** Gets the new features | **Stable.** For everyone who doesn't want a beta, and for Mac |
> | Download | [`rust-v1.0.351`](https://github.com/mixooo/Soranix/releases/tag/rust-v1.0.351), marked *Pre-release* | [marked *Latest*](https://github.com/mixooo/Soranix/releases/latest) |
> | Files are called | `Soranix-Rust-...` | `Soranix-...` |
> | Systems | Windows, Linux | Windows, Mac, Linux |
> | Code | [`rust-builds`](https://github.com/mixooo/Soranix/tree/rust-builds), this branch | [`main`](https://github.com/mixooo/Soranix/tree/main) |
>
> Both can be installed next to each other. Each has its own settings, logins and updates.
>
> **Still to come:** a Mac download and SoundCloud sign-in on Linux. SoundCloud playback works on Linux.
>
> It is based on [Alanquintana0/SonarixRust](https://github.com/Alanquintana0/SonarixRust). Its history is separate from `main`. What it can do is listed in [whats-new.txt](crates/soranix-native/assets/whats-new.txt).
>
> **Good to know:** YouTube sometimes asks for a robot check and refuses a song. Soranix says so; it usually works again after a few minutes. Spotify Free plays through YouTube Music, so it is affected too.

**A classic-style native desktop music player written in Rust for Spotify (Premium or Free), YouTube Music, Yandex Music, SoundCloud, Pandora (USA), internet radio, TuneIn, Plex, Navidrome, Jellyfin, and your own files.**

Built with **Rust, GTK 3, Cairo, GStreamer, and `librespot`** — no Electron, no WebKit, and no JavaScript runtime. Includes six built-in Winamp [skins](crates/soranix-native/assets/skins/CREDITS.txt), dockable multi-window layout, 10-band equalizer, 42 Cairo visualizers, synced lyrics (LRCLIB + local `.lrc`), IRC-style song comments, mixed playlists across every service, Discord Rich Presence, Last.fm scrobbling, and a local HTTP/MCP API.

> Unofficial and fan-made. Not made, endorsed, or supported by Spotify, YouTube, SoundCloud, Plex, Pandora, Navidrome, Radio Browser, TuneIn, Discord, or Last.fm. All trademarks belong to their respective owners.

---

## Music services

Pick a service when Soranix starts, or switch any time by clicking the logo in the bottom-right corner of the main player. Each service has its own accent color:

- **Spotify** (green) — **Free** or **Premium**:
  - **Spotify Free (no Premium, no Client ID):** signs in on `open.spotify.com` (automatic cookie capture via Chromium CDP or isolated Firefox login window, or manual `sp_dc` paste). Your library, Liked Songs, Saved Albums, playlists, and search come from Spotify, while audio plays through Soranix's YouTube Music pipeline.
  - **Spotify Premium (direct Spotify streaming):** uses OAuth PKCE token sign-in and streams 320 kbps audio directly from Spotify via **`librespot`** into GStreamer (with full EQ, balance, and visualizers), with Spotify Connect and MPRIS support.
- **YouTube Music** (red) plays songs and live links, with optional video in Now Playing. Similar songs can follow the end of your list. Sign in with Google for thumbs up and down, Liked Music, saved albums, your own Discover page, and adding songs to your playlists.
- **Yandex Music** offers search, Discover, My Wave with mood, character and language settings, liked songs, favorite artists and albums, playlists, and lyrics.
- **SoundCloud** (orange): Discover cover cards, search, Likes, playlists, and live timed song comments. Optional sign-in on SoundCloud's own page (Windows).
- **Radio** (mint green): tens of thousands of live internet radio stations from [Radio Browser](https://www.radio-browser.info/), with tabbed **Discover new music** cover cards (Top Voted, Most Played, Recently Played, Lo-Fi & Chill, Jazz, Rock, Pop, News & Talk) and local Favorite stations. No account required.
- **TuneIn** (teal): live stations and podcasts with **Discover new music**, **Browse TuneIn** (Trending, Local radio, Music, News & talk, Sports, By location, By language, Podcasts), and local Favorite stations. No account required.
- **Local player** (light blue): your own MP3, FLAC, M4A, OGG/Opus, and WAV files with tags, embedded/folder covers, `.lrc` lyrics, folder browsing, and sorting. No sign-in, no internet.
- **Navidrome** (violet): any Navidrome / Subsonic / OpenSubsonic server with Discover cover cards, All songs, Starred songs/albums/artists, playlists, cover art, lyrics, scrobbling, and private PEM CA certificate support.
- **Plex** (gold): your own Plex Media Server with Discover cover cards, Top rated songs/albums/artists, music library switching, playlists, and direct audio streaming.
- **Jellyfin** plays from your own server and shows your favorites and playlists.
- **Pandora** (blue, USA only): your Pandora stations, Shuffle (all stations), and Discover.
- **Mixed playlists:** combine tracks from any service (and local files) into a single playlist, color-coded by service.

---

## Downloads & Packaging

| System | File |
|---|---|
| Windows (x64) | `Soranix-Rust-<version>-windows-x64.msi` |
| Linux (x64) | `Soranix-Rust-<version>-linux-x86_64.AppImage` |

### Running the Linux AppImage

```bash
chmod +x Soranix-Rust-<version>-linux-x86_64.AppImage
./Soranix-Rust-<version>-linux-x86_64.AppImage
```

### Windows installer

The `.msi` installs for you alone into `%LOCALAPPDATA%\Programs\Soranix Rust`, with Start menu and desktop shortcuts called **Soranix Rust**. It brings all the libraries it needs. To make a portable folder instead, see [Portable folder on Windows](#portable-folder-on-windows).

---

## Features

### Player, windows, and skins
- **Classic 6-window layout:** Main Player, Playlist Editor (always what plays and what comes next; your own playlist waits under List options), Soranix Library, 10-band Equalizer, Visualizer, and Now Playing (with Cover Art / Video / Synced Lyrics / Comments).
- **Dockable & resizable windows:** drag the main player on X11 to move docked windows together; drag the transparent bottom-right grip on any panel to resize; double-click a title bar to shade/roll up; single taskbar entry for the window group.
- **Skins of three kinds:** classic Winamp (`.wsz`), modern Winamp (`.wal`) and Windows Media Player (`.wmz`), with their own shapes, buttons, drawers and scripts. The scripts run boxed in: no files, no network. The **Skin browser** (Alt+S) shows a picture of each one before you wear it; drop a skin, several, or a ZIP full of them onto Soranix to add them. `--no-skin` starts without one. Includes 6 built-in skins (`Classic`, `Classic Amber`, `Classic Cherry`, `Classic Emerald`, `Bento Classified`, `Nucleo NLog`), `region.txt` window transparency masks, auto-sampled theme palettes for skins without `gen.bmp`/`genex.bmp`, and a skin-reactive pixelated Soranix badge.
- **10-band Equalizer & 42 Visualizers:** GStreamer 10-band EQ with presets and per-song Auto-EQ; 42 native Cairo visualizer effects, in the skin's own colours if you like, with optional synced lyrics and comments overlays.
- **MilkDrop** uses OpenGL 3 and supports your own `.milk` and `.json` presets, lyrics and comments. Open **Get more presets...** to try a preset, keep one or add the whole list. Press Space for the next preset, Backspace for the previous one, or double-click for full screen. See the [MilkDrop and preset licenses](crates/soranix-native/assets/milkdrop/LICENSE.txt).
- **Settings** searches names and descriptions across all pages in the selected language and English. Press `Ctrl+P` for Settings and `Ctrl+F` to focus the search box. **Settings > General > Open the log folder** opens the folder for local crash reports.
- **Spotify** reuses catalog pages and public link details. Right-click a playlist you own to change its collaboration setting.
- **Date added** sorts your own files, and the songs of Spotify, SoundCloud likes, Jellyfin, Navidrome, Plex and Yandex Music that come with a date.
- **MilkDrop** can span two touching displays at the same scale on Windows and X11. The visualizer, lyrics and video do less work when their windows are hidden.
- **About Soranix** includes an offline version history for the Rust player.
- **Playback recovery** tries to resume a stream that ends early. A broken song can be skipped without counting it as a manual skip. Soranix also keeps the parts it can read from a damaged settings or playlist file.
- **Now Playing:** Cover Art, optional YouTube Music video (up to 480p), synced lyrics from LRCLIB or local `.lrc` files with 0.1s timing offset controls and 10 lyrics themes.
- **Integrations:** Discord Rich Presence, Last.fm scrobbling, system tray (Linux AppIndicator), global hotkeys (X11), call ducking (`pactl` on Linux), and a local HTTP/MCP API (`127.0.0.1:8889`).

**Every feature and how to use it: [the guide](docs/GUIDE.md).** In Soranix, press `F1`.

### Keyboard shortcuts

| Action | Keys |
|---|---|
| Play / pause | `Space` |
| Classic transport | `Z` previous, `X` play, `C` pause, `V` stop, `B` next |
| Seek ±5 seconds | `←` / `→` |
| Volume ±5% | `↑` / `↓` (or mouse wheel over the player) |
| Shuffle / repeat | `S` / `R` |
| Open library | `L` (or click the **Eject `⏏`** button on the player) |
| Double size / Settings | `O A I D V` vertical buttons on the main player |

---

## Building from source (Rust)

### Prerequisites

- **Rust** (stable toolchain via [rustup](https://rustup.rs/))
- **C compiler** (`gcc` / `clang`) and **`pkg-config`**
- **GTK 3** development libraries (`gtk+-3.0`, `cairo`, `pango`, `gdk-pixbuf-2.0`)
- **GStreamer 1.0** development libraries and plugins (`base`, `good`, `bad`, `ugly` for MP3/AAC/Opus/FLAC/HLS playback)

#### Linux

- **Fedora:**
  ```bash
  sudo dnf install gcc pkg-config gtk3-devel gstreamer1-devel gstreamer1-plugins-base-devel \
      gstreamer1-plugins-good gstreamer1-plugins-bad-free gstreamer1-plugins-ugly-free
  ```
- **Ubuntu / Debian:**
  ```bash
  sudo apt install build-essential pkg-config libgtk-3-dev libgstreamer1.0-dev \
      libgstreamer-plugins-base1.0-dev gstreamer1.0-plugins-good gstreamer1.0-plugins-bad \
      gstreamer1.0-plugins-ugly gstreamer1.0-libav
  ```
- **Arch Linux:**
  ```bash
  sudo pacman -S base-devel pkgconf gtk3 gstreamer gst-plugins-base gst-plugins-good \
      gst-plugins-bad gst-plugins-ugly
  ```

#### Windows (native build via MSYS2 UCRT64)

1. Install [MSYS2](https://www.msys2.org/) and open the **UCRT64** shell:
   ```bash
   pacman -S mingw-w64-ucrt-x86_64-gcc mingw-w64-ucrt-x86_64-pkgconf \
       mingw-w64-ucrt-x86_64-gtk3 mingw-w64-ucrt-x86_64-gstreamer \
       mingw-w64-ucrt-x86_64-gst-plugins-base mingw-w64-ucrt-x86_64-gst-plugins-good \
       mingw-w64-ucrt-x86_64-gst-plugins-bad mingw-w64-ucrt-x86_64-gst-plugins-ugly
   ```
2. Install [Rust](https://rustup.rs/) and its `x86_64-pc-windows-gnu` toolchain:
   ```bash
   rustup toolchain install stable-x86_64-pc-windows-gnu
   ```

#### Portable folder on Windows

With the packages and the toolchain above installed, run this in the UCRT64 shell or Git Bash:

```bash
OUT=/c/Soranix-Rust ./scripts/portable-windows.sh
```

It builds Soranix and puts it in `C:\Soranix-Rust` with everything it needs. Start it with `Start Soranix.cmd`. The folder can be copied to another PC; its settings stay inside it.

#### Installer on Windows

```powershell
scripts\build-msi.ps1 C:\Soranix-Rust out -Wix tools\wix3
```

It makes `Soranix-Rust-<version>-windows-x64.msi` from the portable folder (a fresh one, never started). It needs the files of [WiX 3.14](https://github.com/wixtoolset/wix3/releases/tag/wix3141rtm) (`wix314-binaries.zip`) in the folder given with `-Wix`.

#### macOS (Apple Silicon & Intel via Homebrew)

```bash
brew install pkgconf gtk+3 gstreamer librsvg adwaita-icon-theme glib-networking libsoup ca-certificates
```

(Homebrew has these ready-made for Apple chips only; on an Intel Mac it has to build them itself.)

---

### Run & test

From the repository root:

```bash
# Run Soranix directly
cargo run --locked -p soranix-native

# Run with local audio files queued from the CLI
cargo run --locked -p soranix-native -- track1.flac track2.mp3

# Build optimized release binary
cargo build --release --locked -p soranix-native

# Run unit tests
cargo test --locked -p soranix-core -p soranix-native
```

*(Ignored integration tests require a local private-CA Subsonic server or live internet access for `public_catalog`.)*

---

### Packaging scripts

Each script builds Soranix and packs it with GTK, GStreamer and everything else it needs. Run it on the system it is for:

```bash
# Linux: one AppImage (also needs patchelf, curl and file; fetches two packing tools, checked by SHA-256)
./scripts/build-appimage.sh

# Windows: a portable folder (from the UCRT64 shell or Git Bash)
./scripts/portable-windows.sh

# macOS: Soranix.app in a DMG
./scripts/build-mac.sh
```

`Soranix --check-package` says whether a package has everything: the sound and video parts, secure streams, pictures, icons, fonts and file dialogs.

(`scripts/build-windows.sh` makes a setup program from Linux, but needs a prepared `target/win` folder that is not in this repository.)

### Builds on GitHub

[`build-rust.yml`](.github/workflows/build-rust.yml) does the same on GitHub's computers for all three systems, checks each package on a system without GTK and GStreamer, starts it, and runs the tests. It starts when something is pushed to a branch whose name begins with `rust-`. The packages are at the bottom of the run's page, under **Artifacts**; nothing is released.

| Package | Needs |
|---|---|
| Windows: `Soranix-Rust-<version>-windows-x64.msi` | Windows 10 or newer. The installer: for your user only, with shortcuts, next to the Electron version if you have it. Settings stay in `%LOCALAPPDATA%\soranix-native` |
| Windows, portable: `Soranix-Rust-<version>-windows-x64.zip` | Windows 10 or newer. Unpack it and open `Start Soranix.cmd` |
| Linux: `Soranix-Rust-<version>-linux-x86_64.AppImage` | A system as new as Ubuntu 24.04 |
| Mac: `Soranix-Rust-<version>-macOS-arm64.dmg` | macOS 15 or newer and an Apple chip. It is not signed by an Apple developer account: the first time, allow it under System Settings > Privacy & Security |

---

## Project layout

| Path | Description |
|---|---|
| `Cargo.toml` | Rust workspace manifest (`soranix-core` + `soranix-native`) |
| `crates/soranix-core/` | Shared async service clients (Navidrome, Plex, Radio Browser, TuneIn, SoundCloud, Pandora), local tag reader, HTTP media proxy, Discord RPC, Last.fm, and local API server |
| `crates/soranix-native/src/main.rs` | Entry point and Windows runtime/environment setup |
| `crates/soranix-native/src/desktop/mod.rs` | Core `App` and `Player` state, GStreamer bus handling, settings persistence (`settings.json`) |
| `crates/soranix-native/src/desktop/audio.rs` | GStreamer `playbin` pipeline, 10-band EQ, balance, spectrum analyzer, and `appsrc` PCM input for `librespot` |
| `crates/soranix-native/src/desktop/catalog.rs` | Spotify Free (`sp_dc` / Pathfinder) and Premium (OAuth PKCE / `librespot` / Connect) integration, YTM track matching |
| `crates/soranix-native/src/desktop/librespot_player.rs` | Native Spotify Premium 320 kbps streaming into GStreamer PCM |
| `crates/soranix-native/src/desktop/sp_browser.rs` | Automatic Spotify login capture via Chromium CDP or isolated Firefox profile |
| `crates/soranix-native/src/desktop/ytm.rs` | Direct YouTube Music catalog search, Discover shelves, VISIONOS stream resolution, caching, and prefetch |
| `crates/soranix-native/src/desktop/library.rs` | Soranix Library UI, per-service sidebars, tabbed Discover cover grids, search, and mixed playlists |
| `crates/soranix-native/src/desktop/skin.rs`, `skin/wal/`, `skin/wmz/`, `skin_browser.rs` | Winamp and Windows Media Player skins and the Skin browser, `region.txt` transparency masks, auto-sampled palettes, pixelated Soranix badge |
| `crates/soranix-native/src/desktop/classic.rs` | Built-in Soranix Classic vector/bitmap skin renderer |
| `crates/soranix-native/src/desktop/ui.rs`, `resize.rs`, `dock.rs`, `group.rs` | Window layout, transparent resize grips, edge docking, taskbar grouping, transport controls |
| `crates/soranix-native/src/desktop/now.rs`, `lyrics.rs`, `comments.rs`, `visual.rs` | Now Playing panel, LRCLIB/local lyrics, YouTube/SoundCloud comments, and 42 Cairo visualizers |
| `docs/GUIDE.md` | The guide; Soranix shows this file in its Guide window (`desktop/guide.rs`) |
| `crates/soranix-native/src/desktop/milk/` | MilkDrop: reading presets, their small programs and shaders, drawing, and the window |
| `crates/soranix-native/assets/` | Embedded built-in `.wsz` skins and app/badge icons |
| `scripts/` | Build & packaging scripts for Linux AppImage, Windows EXEs, and macOS DMG |

---

## Updates

Soranix reads a small list, `latest.json`, at the start and every six hours: it says which version is the newest and where its packages are. After a yes it downloads the package, checks its signature, tries whether it runs, and takes its place. If anything goes wrong, the old version stays.

The list always lies at the same address: `https://github.com/mixooo/Soranix/releases/download/rust-updates/latest.json`. The release `rust-updates` holds nothing else, and has to stay a **pre-release**. So nothing is offered to anybody until the list is changed, and the Electron version, which only looks at the release marked as the latest, never sees any of this.

To publish a version:

1. Raise the version in `Cargo.toml`, and build the packages (`Soranix-Rust-<version>-...`). An installed copy takes the `.msi`, a portable one the `.zip`, so a release needs both. Put them all in one folder.
2. Sign them, which also writes `latest.json` there: `sign-update release <key file> mixooo/Soranix rust-v<version> <notes file> <folder>` (it is in `scripts/sign-update`; `cargo build --release` there makes it).
3. Make the release `rust-v<version>` with the packages, as a pre-release (never as the latest release).
4. Last, put the new `latest.json` in the release `rust-updates`, in place of the old one. Now everybody is offered it.

The key file is secret and belongs neither in this repository nor in a release. Keep a copy of it in a safe place: without it, copies that are already installed accept no update any more.

To try updates before anybody else gets them, build with `SORANIX_TEST_UPDATES=owner/name`: that build looks into that repository instead. Never give such a build to users.

---

## Privacy

- All settings, playlists, and cached metadata stay on your machine (`~/.config/soranix-native/` on Linux, `%LOCALAPPDATA%\soranix-native\` or `Soranix Data` in portable mode on Windows, `~/Library/Application Support/soranix-native/` on macOS). There is no Soranix server.
- Visualizers analyze audio locally inside GStreamer; nothing is recorded or transmitted.
- Local player reads only the folders and files you select.
- Lyrics (LRCLIB), Last.fm scrobbling, Discord Rich Presence, and optional `yt-dlp` fallback are only contacted when used.

---

## Credits

Thanks to everyone who helped build Soranix.

**SORANIX**

- **[mixooo](https://github.com/mixooo)**: made Soranix, and brought its features to Rust
- **[Alanquintana0](https://github.com/Alanquintana0)** and **[HurryChocolate](https://github.com/HurryChocolate)**: started the app in Rust from scratch, together
- **[vzpr](https://github.com/UsefAyman)**: made Soranix faster, fixed its settings; the first Mac and Linux builds in Rust
- **[jasonkemm](https://github.com/jasonkemm)**: Soranix for Android, Pandora, TuneIn, Favorites and Recent, startup sound, skinned window frames, and many fixes
- **[brandonpierce](https://github.com/brandonpierce)**: Mac fixes, the Windows build on GitHub, FLAC and download fixes, skin colours
- **[zubir2k](https://github.com/zubir2k)**: Plex, Radio, portable mode, Bahasa Melayu, Local API additions
- **[seegerd89](https://github.com/seegerd89)**: Navidrome, Linux window fixes, skin colours in Now Playing
- **[guiserrao85](https://github.com/guiserrao85)**: Brazilian Portuguese, sorting your music, windows that snap while you resize them
- **[ChrisNourse](https://github.com/ChrisNourse)**: Go to album, a resizable Up Next window, YouTube Music fixes
- **[GhettoBarbieHoodRat](https://github.com/GhettoBarbieHoodRat)**: windows that keep their place, skin fixes
- **[yeager](https://github.com/yeager)**: Swedish, and the translation system
- **[csekri](https://github.com/csekri)**: Jellyfin
- **[Breakerz](https://github.com/Breakerz)**: the Local API, and MCP for AI agents
- **[Yodalus](https://github.com/Yodalus)**: Yandex Music, Russian
- **[SDNick484](https://github.com/SDNick484)**: support for Linux distribution packages
- **[ktxed](https://github.com/ktxed)**: sharp sizes on Retina screens
- **[nowimhere3](https://github.com/nowimhere3)**: MilkDrop fullscreen across two screens

Built with:

- Rust ecosystem: [gtk-rs](https://gtk-rs.org/), [gstreamer-rs](https://gitlab.freedesktop.org/gstreamer/gstreamer-rs), [librespot](https://github.com/librespot-org/librespot), [reqwest](https://github.com/seanmonstar/reqwest), [tokio](https://tokio.rs/), [axum](https://github.com/tokio-rs/axum).
- Music & metadata services: [LRCLIB](https://lrclib.net), [Radio Browser](https://www.radio-browser.info/), [Last.fm API](https://www.last.fm/api), [yt-dlp](https://github.com/yt-dlp/yt-dlp).
- Text fonts: Audiowide, Orbitron, Fredoka, Comic Neue, VT323, Exo 2, Righteous and Varela Round, under the SIL Open Font License.
- Built-in skins: Classic (four colors), Bento Classified by [Victhor](https://victhor.deviantart.com/), and Nucleo NLog — see [crates/soranix-native/assets/skins/CREDITS.txt](crates/soranix-native/assets/skins/CREDITS.txt).

## License

[MIT](LICENSE). This software is provided "as is", without warranty of any kind.
