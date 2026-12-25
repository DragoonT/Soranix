<div align="center">

<img src="docs/screenshots/banner.png" alt="Soranix" width="100%">

### The classic desktop player, for all the music you have today

Eleven music services, one skinned player. Real Winamp and Windows Media Player skins, synced lyrics, 42 visualizers, MilkDrop,<br>and playlists that mix songs from everywhere.

[![Rust beta](https://img.shields.io/badge/Rust_beta-1.0.351-1DB954?style=for-the-badge&labelColor=12131f)](https://github.com/mixooo/Soranix/releases/tag/rust-v1.0.351)
[![Stars](https://img.shields.io/github/stars/mixooo/Soranix?style=for-the-badge&color=FFCC00&labelColor=12131f)](../../stargazers)
[![Discord](https://img.shields.io/badge/discord-join-5865F2?style=for-the-badge&logo=discord&logoColor=white&labelColor=12131f)](https://discord.gg/NGJ5wzVEd5)
[![MIT license](https://img.shields.io/badge/license-MIT-B07CFF?style=for-the-badge&labelColor=12131f)](LICENSE)

**[Download](#download)** · **[Services](#one-player-eleven-ways-to-listen)** · **[Skins](#your-winamp-skins-on-every-window)** · **[Visualizers](#42-visualizers-and-milkdrop)** · **[Lyrics](#lyrics-that-look-the-part)** · **[Setup](#one-time-setup)** · **[All features](#every-feature)** · **[Build it](#building-from-source-rust)** · **[Guide](docs/GUIDE.md)** · **[Contributors](#credits)** · **[Website](https://soranix.pages.dev/)**

<img src="docs/screenshots/hero.gif" alt="Soranix playing music while its skin and music service change: Spotify, YouTube Music, Jellyfin, Navidrome, SoundCloud, Plex, Yandex Music and local files" width="100%">

<sub>Real windows. The pictures on this page were made with Soranix (Electron) 1.0.350; the Rust version has the same look. The songs, artists, stations and covers are made up for the pictures.</sub>

</div>

## Two versions: Soranix (Rust) and Soranix (Electron)

**This is Soranix (Rust) BETA**, the new Soranix, written from scratch in Rust. New features come here. It is a beta: expect bugs. The older one, Soranix (Electron), is on the branch [`electron-builds`](https://github.com/mixooo/Soranix/tree/electron-builds).

| | **Soranix (Rust)** | **Soranix (Electron)** |
|---|---|---|
| State | **BETA.** Gets the new features | **Stable.** For everyone who doesn't want a beta, and for Mac |
| Download | [Rust beta 1.0.351](https://github.com/mixooo/Soranix/releases/tag/rust-v1.0.351), marked *Pre-release* | [Latest release](../../releases/latest) |
| Files are called | `Soranix-Rust-<version>...` | `Soranix-<version>...` |
| Systems | Windows, Linux | Windows, Mac, Linux |
| Windows installer | about 49 MB | about 125 MB |
| Services | All eleven (SoundCloud sign-in: Windows only) | All eleven |
| Skins | `.wsz`, `.wal` and `.wmz` | `.wsz`, `.wal` and `.wmz` |
| Code | [`main`](../../tree/main), this page | [`electron-builds`](https://github.com/mixooo/Soranix/tree/electron-builds) |

They are two separate apps. You can install both next to each other: each has its own settings, logins and updates, and neither replaces the other. **Everything below is about Soranix (Rust).**

## Download

| System | File on the [release page](https://github.com/mixooo/Soranix/releases/tag/rust-v1.0.351) |
|---|---|
| **Windows** 10 or 11 (x64) | `Soranix-Rust-<version>-windows-x64.msi` |
| **Linux** (x64), as new as Ubuntu 24.04 | `Soranix-Rust-<version>-linux-x86_64.AppImage` |
| **Mac** | No download yet: [build it yourself](#building-from-source-rust), or take [Soranix (Electron)](../../releases/latest) |
| **Android** (test) | A project of its own, on the branch [`electron-builds`](https://github.com/mixooo/Soranix/tree/electron-builds/mobile) |

First time? [Install notes](#install-notes) · [One-time setup](#one-time-setup) · press `F1` in Soranix for the guide.

## One player, eleven ways to listen

Pick a service when Soranix starts, or switch with the logo on the player. Each one has its own color, and the windows and buttons stay the same.

<table>
<tr>
<td width="50%" valign="top"><img src="docs/screenshots/service-spotify.png" alt="Soranix playing Spotify, in its own color"><br><img src="docs/screenshots/logo-spotify.png" height="22" alt=""> <b>Spotify</b><br><sub>Premium with Spotify's own sound, or Free with no Client ID</sub></td>
<td width="50%" valign="top"><img src="docs/screenshots/service-ytm.png" alt="Soranix playing YouTube Music, in its own color"><br><img src="docs/screenshots/logo-ytm.png" height="22" alt=""> <b>YouTube Music</b><br><sub>Works without signing in; sign in for your likes and playlists</sub></td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/screenshots/service-sc.png" alt="Soranix playing SoundCloud, in its own color"><br><img src="docs/screenshots/logo-sc.png" height="22" alt=""> <b>SoundCloud</b><br><sub>Official API, with comments that pop up at their moment in the song</sub></td>
<td width="50%" valign="top"><img src="docs/screenshots/service-jf.png" alt="Soranix playing Jellyfin, in its own color"><br><img src="docs/screenshots/logo-jf.png" height="22" alt=""> <b>Jellyfin</b><br><sub><b>New.</b> The music on your own Jellyfin server</sub></td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/screenshots/service-ym.png" alt="Soranix playing Yandex Music, in its own color"><br><img src="docs/screenshots/logo-ym.png" height="22" alt=""> <b>Yandex Music</b><br><sub><b>New, in test.</b> My Wave, likes, artists, albums and playlists</sub></td>
<td width="50%" valign="top"><img src="docs/screenshots/service-nd.png" alt="Soranix playing Navidrome, in its own color"><br><img src="docs/screenshots/logo-nd.png" height="22" alt=""> <b>Navidrome</b><br><sub>Your own server, or any Subsonic / OpenSubsonic one</sub></td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/screenshots/service-px.png" alt="Soranix playing Plex, in its own color"><br><img src="docs/screenshots/logo-px.png" height="22" alt=""> <b>Plex</b><br><sub>Your own Plex Media Server, found by itself when you sign in</sub></td>
<td width="50%" valign="top"><img src="docs/screenshots/service-lf.png" alt="Soranix playing Local files, in its own color"><br><img src="docs/screenshots/logo-lf.png" height="22" alt=""> <b>Local files</b><br><sub>MP3, FLAC, M4A, OGG, Opus and WAV, with tags, covers and lyrics</sub></td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/screenshots/service-rb.png" alt="Soranix playing Radio, in its own color"><br><img src="docs/screenshots/logo-rb.png" height="22" alt=""> <b>Radio</b><br><sub>Tens of thousands of live stations, or any stream by its address</sub></td>
<td width="50%" valign="top"><img src="docs/screenshots/service-ti.png" alt="Soranix playing TuneIn, in its own color"><br><img src="docs/screenshots/logo-ti.png" height="22" alt=""> <b>TuneIn</b><br><sub>Live stations and podcasts, no account needed</sub></td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/screenshots/service-pd.png" alt="Soranix playing Pandora, in its own color"><br><img src="docs/screenshots/logo-pd.png" height="22" alt=""> <b>Pandora</b><br><sub>In test, USA only. Your stations, thumbs and shuffle</sub></td>
<td width="50%" valign="top"><img src="docs/screenshots/favorites.png" alt="The Favorites page with playlists, albums and stations from many services"><br><b>Favorites, across all of them</b><br><sub>Keep playlists, albums and stations in one place. Playing one switches service for you.</sub></td>
</tr>
</table>

### Mix them in one playlist

Put songs from any service, and your own files, side by side. Each keeps its service's color, and Soranix switches over by itself when the next song lives somewhere else.

<p align="center"><img src="docs/screenshots/mixed-playlist.png" alt="A mixed playlist with songs from eight services, each in its service's color" width="100%"></p>

## Your Winamp skins, on every window

Drop a Winamp skin on Soranix, classic (`.wsz`) or modern (`.wal`), or a Windows Media Player skin (`.wmz`). The **Skin browser** (`Alt+S`) shows each one before you put it on. The player, equalizer and playlist wear it, and so do the library, Now Playing, the visualizer and Settings: frames, buttons, scrollbars and colors. These six are built in, and the [Winamp Skin Museum](https://skins.webamp.org/) has thousands more.

<table>
<tr>
<td width="50%" align="center"><img src="docs/screenshots/skin-classic.png" alt="Soranix wearing the Classic skin: player, equalizer and Now Playing"><br><b>Classic</b></td>
<td width="50%" align="center"><img src="docs/screenshots/skin-nlog.png" alt="Soranix wearing the Nucleo NLog skin: player, equalizer and Now Playing"><br><b>Nucleo NLog</b></td>
</tr>
<tr>
<td width="50%" align="center"><img src="docs/screenshots/skin-cherry.png" alt="Soranix wearing the Classic Cherry skin: player, equalizer and Now Playing"><br><b>Classic Cherry</b></td>
<td width="50%" align="center"><img src="docs/screenshots/skin-emerald.png" alt="Soranix wearing the Classic Emerald skin: player, equalizer and Now Playing"><br><b>Classic Emerald</b></td>
</tr>
<tr>
<td width="50%" align="center"><img src="docs/screenshots/skin-bento.png" alt="Soranix wearing the Bento Classified skin: player, equalizer and Now Playing"><br><b>Bento Classified</b></td>
<td width="50%" align="center"><img src="docs/screenshots/skin-amber.png" alt="Soranix wearing the Classic Amber skin: player, equalizer and Now Playing"><br><b>Classic Amber</b></td>
</tr>
</table>

Prefer no skin? Soranix has its own look, tinted by the service you play:

<p align="center"><img src="docs/screenshots/skin-soranix.png" alt="Soranix's own look, with no skin" width="70%"></p>

## 42 visualizers, and MilkDrop

They draw what Soranix is playing, in a window you can resize. Pick one, or get a new look with every song.

<p align="center"><img src="docs/screenshots/visualizers.gif" alt="Twelve of the visualizers moving to the music: fire bars, retro grid, digital rain, kaleidoscope, city skyline, northern lights, ridge lines, spiral, piano keys, heart, plasma and neon mirror" width="100%"></p>

**MilkDrop** is here too, with 62 presets built in and more than 1,700 to try from inside Soranix. Your own `.milk` and `.json` presets work as well. Run it full screen, also over two displays, with the lyrics or the comments on top.

<p align="center"><img src="docs/screenshots/milkdrop.jpg" alt="Six MilkDrop presets" width="100%"></p>

## Lyrics that look the part

Synced lyrics that follow the song, in more than 30 themes. Wrong or missing? Search for the right ones, shift the timing, or upload your own.

<p align="center"><img src="docs/screenshots/lyrics-themes.png" alt="Twelve lyrics themes: Sunset, Neon, Karaoke, Ocean, Synthwave, Matrix, Galaxy, Fire, Paper, Sakura, Newspaper and Handheld" width="100%"></p>

## And the small things

<table>
<tr>
<td width="50%" valign="top"><img src="docs/screenshots/comments.png" alt="Song comments scrolling by like an IRC channel"><br><b>Comments, IRC style</b><br><sub>The song's SoundCloud or YouTube comments scroll by like it's 1999.</sub></td>
<td width="50%" valign="top"><img src="docs/screenshots/settings.png" alt="The Settings window and the guide"><br><b>Settings you can search, and a guide on F1</b><br><sub><b>Show me</b> buttons open the thing you're reading about.</sub><br><br><img src="docs/screenshots/mini-mode.png" alt="Mini mode: just the player bar"><br><b>Mini mode</b><br><sub><code>Ctrl + M</code> shrinks the player to a bar.</sub></td>
</tr>
</table>

- **10-band equalizer** with the classic presets
- **Discord** "Listening to" activity and **Last.fm** scrobbling
- **Local API and MCP**: control the player from scripts, home automation or an AI agent
- **Downloads and playlist import** (not from SoundCloud, whose rules forbid it)
- **Five languages**: English, Swedish, Bahasa Melayu, Brazilian Portuguese and Russian, and [you can add yours](#languages-and-translations)
- **Few Spotify requests**, so you don't hit Spotify's cooldowns

> Unofficial, fan-made project. Not made, endorsed or supported by Spotify, YouTube, SoundCloud, Yandex, Plex, Jellyfin, Pandora, Navidrome, Radio Browser, TuneIn, Discord or Last.fm. "Spotify" is a trademark of Spotify AB; "YouTube Music" is a trademark of Google LLC; "SoundCloud" is a trademark of SoundCloud Global Limited & Co. KG; "Pandora" is a trademark of Pandora Media, LLC; "Discord" is a trademark of Discord Inc.; "Last.fm" is a trademark of Last.fm Ltd.

---

## Install notes

### Windows

Download the `.msi` and run it.

- Installs for your Windows user only (no administrator rights) into `%LOCALAPPDATA%\Programs\Soranix Rust`, with Start menu and desktop shortcuts called **Soranix Rust**. It brings all the libraries it needs.
- The installer isn't code-signed, so Windows may show a blue "Windows protected your PC" window the first time: **More info > Run anyway**.
- **Updates:** Soranix looks for a new version at the start and every six hours, and **asks before installing** anything. It checks the signature of what it downloads, closes for a moment and opens again. Your settings and logins stay. **Settings > General > Check for updates** checks right away.

### Linux

Make the AppImage executable and run it:

```bash
chmod +x Soranix-Rust-<version>-linux-x86_64.AppImage
./Soranix-Rust-<version>-linux-x86_64.AppImage
```

Linux is hardly tested so far. **Still to come:** signing in to SoundCloud there (playing works), and everything in one window for tiling desktops.

### Portable mode

Put an empty file called `portable.txt` next to Soranix's program. Settings, logins and lists then stay in a `data` folder beside it, for a USB drive for example. You can also [make a portable folder](#portable-folder-on-windows).

### Good to know

YouTube sometimes asks for a robot check and refuses a song. Soranix says so; it usually works again after a few minutes. Spotify Free plays through YouTube Music, so it is affected too.

## One-time setup

**Spotify Free (any account, no setup):** pick **Spotify Free** on Spotify's page in the library and sign in on Spotify's own page. Your playlists and Liked Songs come from Spotify, and the sound comes from YouTube Music. Switch later in **Settings > Music services > Spotify mode**.

**Spotify Premium (Spotify's own sound):** Soranix talks to Spotify through **your own** free Spotify developer app. You do this once, in three steps on Spotify's page in the library:

1. **Link your Spotify app.** On <https://developer.spotify.com/dashboard> press **Create app**, tick **Web API**, and add `http://127.0.0.1:8888/` as Redirect URI (exactly like this, with the `/` at the end). Under **User Management** add the email of every Spotify account you'll sign in with, your own included.
2. **Your Client ID.** Copy the **Client ID**, not the secret, into Soranix.
3. **Connect.** Sign in with the same Premium account. After that, Soranix connects by itself.

<details>
<summary><b>All the other services</b> (most need no setup at all)</summary>

**Your own music files:** pick **Local**, then drop files or folders on Soranix. MP3, FLAC, M4A, OGG, Opus and WAV work.

**YouTube Music needs no setup.** Sign in from the library to get your Liked Music, saved albums and playlists.

**SoundCloud needs no setup either:** searching, Discover and playing work right away. For your likes and playlists, press **Sign in to SoundCloud** in the library (Windows). Everyone who isn't signed in shares a daily number of plays, so songs can stop until the next day.

**Radio and TuneIn need no setup** and no account.

**Navidrome, Plex and Jellyfin:** pick yours with the logo and sign in to your own server from the library. Navidrome also covers other Subsonic / OpenSubsonic servers.

**Yandex Music (test):** press **Sign in to Yandex Music** in the library, or **Paste token...** to sign in from your own browser (on Linux, use **Paste token...**).

**Pandora (test, USA only):** sign in from the library. Your stations are listed as playlists. Right-click a song for **Thumbs up**, **Thumbs down** and **I'm tired of this song**.

**Last.fm and Discord (optional):** **Settings > Music services** has both, with the steps.

</details>

## Every feature

[The guide](docs/GUIDE.md) shows how to use each one. In Soranix, press `F1`.

<details>
<summary><b>Music services</b></summary>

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

</details>

<details>
<summary><b>Player, windows, skins, visualizers and more</b></summary>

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
- **Now Playing:** Cover Art, optional YouTube Music video (up to 480p), synced lyrics from LRCLIB or local `.lrc` files with 0.1s timing offset controls and more than 30 lyrics themes.
- **Integrations:** Discord Rich Presence, Last.fm scrobbling, system tray (Linux AppIndicator), global hotkeys (X11), call ducking (`pactl` on Linux), and a local HTTP/MCP API (`127.0.0.1:8889`).


</details>

## Keyboard shortcuts

| Action | Keys |
|---|---|
| Play / pause | `Space` |
| Classic keys | `Z` previous, `X` play, `C` pause, `V` stop, `B` next |
| Next / previous song | `Ctrl + →` / `Ctrl + ←` |
| Seek 5 seconds | `←` / `→` |
| Volume | `↑` / `↓`, or the mouse wheel over the player |
| Mute | `Ctrl + Shift + ↓` |
| Shuffle / repeat | `S` / `R` |
| Open the library / search | `L` / `Ctrl + K` |
| Search inside the open list | `Ctrl + F` |
| Settings / guide | `Ctrl + P` / `F1` |
| Skin browser / equalizer | `Alt + S` / `Alt + G` |
| Mini mode / double size | `Ctrl + M` / `Ctrl + D` |

All of them are in **About Soranix > Keyboard shortcuts**.

---

## Local API

Scripts, home automation and AI agents on the same computer can see what plays and press the player's buttons. It's off until you turn it on in **Settings > Advanced and reset > Local API**, where you also copy its token.

| Request | What it does |
|---|---|
| `GET /api/v1/status` | What plays, its position, the volume, shuffle and repeat |
| `POST /api/v1/play`, `pause`, `toggle`, `stop`, `next`, `prev` | The player's buttons |
| `POST /api/v1/volume` with `{"volume": 40}` | The volume, 0 to 100 |
| `POST /api/v1/seek` with `{"position_ms": 60000}` | Jumps to a moment in the song |
| `POST /api/v1/shuffle` with `{"shuffle": true}` | Shuffle on or off |
| `POST /api/v1/repeat` with `{"repeat": "all"}` | Repeat: `off`, `all` or `one` |
| `GET /api/v1/cover` | The playing song's cover picture |

```
curl -H "Authorization: Bearer <token>" http://127.0.0.1:8889/api/v1/status
curl -X POST -H "Authorization: Bearer <token>" http://127.0.0.1:8889/api/v1/toggle
```

In Windows PowerShell 5.1, `curl` is another command: type `curl.exe`.

Only this computer can connect, unless you turn on access from your own network in the same place. Web pages can't use it. Anyone with the token can control the player: make a new one if it leaks.

### For AI agents (MCP)

The same API speaks [MCP](https://modelcontextprotocol.io) at `http://127.0.0.1:8889/mcp`, so an agent can answer "what's playing?" or "next song, a bit quieter". It has three tools: `get_status`, `control` (play, pause, toggle, stop, next, prev) and `set_volume`.

**Settings > Advanced and reset > Local API** copies what to paste in your agent, token included:

| Agent | What you get |
|---|---|
| Claude Code | `claude mcp add --transport http soranix http://127.0.0.1:8889/mcp --header "Authorization: Bearer <token>"` |
| GitHub Copilot CLI | `copilot mcp add --transport http --header "Authorization: Bearer <token>" soranix http://127.0.0.1:8889/mcp` |
| Gemini CLI | `gemini mcp add --scope user --transport http --header "Authorization: Bearer <token>" soranix http://127.0.0.1:8889/mcp` |
| Codex | Lines for `~/.codex/config.toml` (`[mcp_servers.soranix]`, `url`, `http_headers`) |
| VS Code, Cursor and others | A `"soranix"` entry (`type`, `url`, `headers`) for `servers` in VS Code's `mcp.json`, or `mcpServers` elsewhere |

Soranix must be running with the local API on. It answers MCP clients of the 2026-07-28 revision and older ones that start with `initialize`. A new token means pasting the setup again.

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

[`build-rust.yml`](.github/workflows/build-rust.yml) does the same on GitHub's computers for all three systems, checks each package on a system without GTK and GStreamer, starts it, and runs the tests. It starts when something is pushed to `main` or to a branch whose name begins with `rust-` (`[skip ci]` in the message skips it, `[only linux]`, `[only windows]` or `[only mac]` builds one). The packages are at the bottom of the run's page, under **Artifacts**; nothing is released.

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

- All settings, playlists, and cached metadata stay on your machine (`~/.config/soranix-native/` on Linux, `%LOCALAPPDATA%\soranix-native\` or `Soranix Data` in portable mode on Windows, `~/Library/Application Support/soranix-native/` on macOS). The only server of Soranix's own is a small one for SoundCloud: not signed in, your SoundCloud searches and the songs you play there are asked through it. It holds the app's key and saves nothing about you.
- Visualizers analyze audio locally inside GStreamer; nothing is recorded or transmitted.
- Local player reads only the folders and files you select.
- Lyrics (LRCLIB), Last.fm scrobbling, Discord Rich Presence, and optional `yt-dlp` fallback are only contacted when used.

---

## Languages and translations

Soranix speaks English, Swedish, Bahasa Melayu, Brazilian Portuguese and Russian: **Settings > General > Language**. The first start follows your system's language.

Each language is one file in [`crates/soranix-native/assets/locales`](crates/soranix-native/assets/locales): the English text on the left, the translation on the right. A text that is missing shows in English. To add a language, add its file there and its name to `LANG` in [`popup.rs`](crates/soranix-native/src/desktop/popup.rs); `cargo test` says what is missing.

---

## Credits

Thanks to everyone who helped build Soranix.

**SORANIX**

<table>
<tr>
<td align="center" width="16%"><a href="https://github.com/mixooo"><img src="https://avatars.githubusercontent.com/u/101706561?s=128&v=4" width="64" height="64" alt="mixooo"><br><sub><b>mixooo</b></sub></a></td>
<td align="center" width="16%"><a href="https://github.com/Alanquintana0"><img src="https://avatars.githubusercontent.com/u/65621524?s=128&v=4" width="64" height="64" alt="Alanquintana0"><br><sub><b>Alanquintana0</b></sub></a></td>
<td align="center" width="16%"><a href="https://github.com/HurryChocolate"><img src="https://avatars.githubusercontent.com/u/65304074?s=128&v=4" width="64" height="64" alt="HurryChocolate"><br><sub><b>HurryChocolate</b></sub></a></td>
<td align="center" width="16%"><a href="https://github.com/UsefAyman"><img src="https://avatars.githubusercontent.com/u/148894319?s=128&v=4" width="64" height="64" alt="vzpr"><br><sub><b>vzpr</b></sub></a></td>
<td align="center" width="16%"><a href="https://github.com/jasonkemm"><img src="https://avatars.githubusercontent.com/u/478188?s=128&v=4" width="64" height="64" alt="jasonkemm"><br><sub><b>jasonkemm</b></sub></a></td>
<td align="center" width="16%"><a href="https://github.com/brandonpierce"><img src="https://avatars.githubusercontent.com/u/10343786?s=128&v=4" width="64" height="64" alt="brandonpierce"><br><sub><b>brandonpierce</b></sub></a></td>
</tr>
<tr>
<td align="center" width="16%"><a href="https://github.com/zubir2k"><img src="https://avatars.githubusercontent.com/u/1905339?s=128&v=4" width="64" height="64" alt="zubir2k"><br><sub><b>zubir2k</b></sub></a></td>
<td align="center" width="16%"><a href="https://github.com/seegerd89"><img src="https://avatars.githubusercontent.com/u/274584556?s=128&v=4" width="64" height="64" alt="seegerd89"><br><sub><b>seegerd89</b></sub></a></td>
<td align="center" width="16%"><a href="https://github.com/guiserrao85"><img src="https://avatars.githubusercontent.com/u/351528161?s=128&v=4" width="64" height="64" alt="guiserrao85"><br><sub><b>guiserrao85</b></sub></a></td>
<td align="center" width="16%"><a href="https://github.com/ChrisNourse"><img src="https://avatars.githubusercontent.com/u/16234527?s=128&v=4" width="64" height="64" alt="ChrisNourse"><br><sub><b>ChrisNourse</b></sub></a></td>
<td align="center" width="16%"><a href="https://github.com/GhettoBarbieHoodRat"><img src="https://avatars.githubusercontent.com/u/248314180?s=128&v=4" width="64" height="64" alt="GhettoBarbieHoodRat"><br><sub><b>GhettoBarbieHoodRat</b></sub></a></td>
<td align="center" width="16%"><a href="https://github.com/yeager"><img src="https://avatars.githubusercontent.com/u/1206564?s=128&v=4" width="64" height="64" alt="yeager"><br><sub><b>yeager</b></sub></a></td>
</tr>
<tr>
<td align="center" width="16%"><a href="https://github.com/csekri"><img src="https://avatars.githubusercontent.com/u/33655751?s=128&v=4" width="64" height="64" alt="csekri"><br><sub><b>csekri</b></sub></a></td>
<td align="center" width="16%"><a href="https://github.com/Breakerz"><img src="https://avatars.githubusercontent.com/u/11214149?s=128&v=4" width="64" height="64" alt="Breakerz"><br><sub><b>Breakerz</b></sub></a></td>
<td align="center" width="16%"><a href="https://github.com/Yodalus"><img src="https://avatars.githubusercontent.com/u/163697398?s=128&v=4" width="64" height="64" alt="Yodalus"><br><sub><b>Yodalus</b></sub></a></td>
<td align="center" width="16%"><a href="https://github.com/SDNick484"><img src="https://avatars.githubusercontent.com/u/1127798?s=128&v=4" width="64" height="64" alt="SDNick484"><br><sub><b>SDNick484</b></sub></a></td>
<td align="center" width="16%"><a href="https://github.com/ktxed"><img src="https://avatars.githubusercontent.com/u/6363327?s=128&v=4" width="64" height="64" alt="ktxed"><br><sub><b>ktxed</b></sub></a></td>
<td align="center" width="16%"><a href="https://github.com/nowimhere3"><img src="https://avatars.githubusercontent.com/u/227704344?s=128&v=4" width="64" height="64" alt="nowimhere3"><br><sub><b>nowimhere3</b></sub></a></td>
</tr>
</table>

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

The Rust version is based on [Alanquintana0/SonarixRust](https://github.com/Alanquintana0/SonarixRust). The history of Soranix (Electron) is part of this branch, too, so everyone who worked on it is among the contributors.

Built with:

- Rust ecosystem: [gtk-rs](https://gtk-rs.org/), [gstreamer-rs](https://gitlab.freedesktop.org/gstreamer/gstreamer-rs), [librespot](https://github.com/librespot-org/librespot), [reqwest](https://github.com/seanmonstar/reqwest), [tokio](https://tokio.rs/), [axum](https://github.com/tokio-rs/axum).
- Music & metadata services: [LRCLIB](https://lrclib.net), [Radio Browser](https://www.radio-browser.info/), [Last.fm API](https://www.last.fm/api), [yt-dlp](https://github.com/yt-dlp/yt-dlp).
- Text fonts: Audiowide, Orbitron, Fredoka, Comic Neue, VT323, Exo 2, Righteous and Varela Round, under the SIL Open Font License.
- Built-in skins: Classic (four colors), Bento Classified by [Victhor](https://victhor.deviantart.com/), and Nucleo NLog — see [crates/soranix-native/assets/skins/CREDITS.txt](crates/soranix-native/assets/skins/CREDITS.txt).

## License

[MIT](LICENSE). This software is provided "as is", without warranty of any kind.
