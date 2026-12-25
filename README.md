<div align="center">

<img src="docs/screenshots/banner.png" alt="Soranix" width="100%">

### The classic desktop player, for all the music you have today

Eleven music services, one skinned player. Real Winamp and Windows Media Player skins, synced lyrics, 42 visualizers, MilkDrop,<br>and playlists that mix songs from everywhere.

[![Latest release](https://img.shields.io/github/v/release/mixooo/Soranix?style=for-the-badge&label=release&color=1DB954&labelColor=12131f)](../../releases/latest)
[![Stars](https://img.shields.io/github/stars/mixooo/Soranix?style=for-the-badge&color=FFCC00&labelColor=12131f)](../../stargazers)
[![Discord](https://img.shields.io/badge/discord-join-5865F2?style=for-the-badge&logo=discord&logoColor=white&labelColor=12131f)](https://discord.gg/NGJ5wzVEd5)
[![MIT license](https://img.shields.io/badge/license-MIT-B07CFF?style=for-the-badge&labelColor=12131f)](LICENSE)

**[Download](#download)** · **[Services](#one-player-eleven-ways-to-listen)** · **[Skins](#your-winamp-skins-on-every-window)** · **[Visualizers](#42-visualizers-and-milkdrop)** · **[Lyrics](#lyrics-that-look-the-part)** · **[Setup](#one-time-setup)** · **[All features](#every-feature)** · **[Guide](docs/GUIDE.md)** · **[Website](https://soranix.pages.dev/)**

<img src="docs/screenshots/hero.gif" alt="Soranix playing music while its skin and music service change: Spotify, YouTube Music, Jellyfin, Navidrome, SoundCloud, Plex, Yandex Music and local files" width="100%">

<sub>Real windows, recorded in Soranix 1.0.350. The songs, artists, stations and covers on this page are made up for the pictures.</sub>

</div>

## Two versions: Soranix (Electron) and Soranix (Rust)

**New: [switch to Soranix (Rust) BETA](../../releases/tag/rust-v1.0.350)** and help make it better. If you want the stable one, stay with Soranix (Electron).

| | **Soranix (Electron)** | **Soranix (Rust)** |
|---|---|---|
| State | **Stable.** Take this one if you're not sure | **BETA.** New, expect bugs |
| Download | [Latest release](../../releases/latest) | [Beta release](../../releases/tag/rust-v1.0.350), marked *Pre-release* |
| Files are called | `Soranix-<version>...` | `Soranix-Rust-<version>...` |
| Systems | Windows, Mac, Linux | Windows, Linux |
| Windows installer | about 125 MB | about 49 MB |
| Services | All eleven | All but Yandex Music (SoundCloud sign-in: Windows only) |
| Code | [`main`](../../tree/main) | [`rust-builds`](../../tree/rust-builds) |

They are two separate apps. You can install both next to each other: each has its own settings, logins and updates, and neither replaces the other. **Everything below is about Soranix (Electron).**

## Download

| | System | File on the [Releases page](../../releases/latest) |
|---|---|---|
| **Windows** | Installer | `Soranix-<version>.msi` |
| | No install, runs from a USB drive | `Soranix-<version>-portable.zip` |
| **Mac** (test build) | Apple Silicon (M1 or newer) | `Soranix-<version>-arm64.dmg` |
| | Intel | `Soranix-<version>-x64.dmg` |
| **Linux** (test build) | Ubuntu, Debian, Mint | `soranix_<version>_amd64.deb` |
| | Other distributions (x64) | `Soranix-<version>-x86_64.AppImage` |
| **Android** (test) | From GitHub Actions, or build it yourself | see [mobile/README.md](mobile/README.md) |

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

**MilkDrop** is here too, with 245 presets built in, more to download from inside Soranix, and your own classic `.milk` files. Run it full screen with the lyrics on top.

<p align="center"><img src="docs/screenshots/milkdrop.jpg" alt="Six MilkDrop presets" width="100%"></p>

## Lyrics that look the part

Synced lyrics that fill in word by word, in more than 30 themes. Wrong or missing? Search for the right ones, shift the timing, or upload your own.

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
- **Few Spotify requests**, so you don't hit [Spotify's cooldowns](#built-to-avoid-spotifys-cooldowns)

> Unofficial, fan-made project. Not made, endorsed or supported by Spotify, YouTube, SoundCloud, Yandex, Plex, Jellyfin, Pandora, Navidrome, Radio Browser, TuneIn, Discord or Last.fm. "Spotify" is a trademark of Spotify AB; "YouTube Music" is a trademark of Google LLC; "SoundCloud" is a trademark of SoundCloud Global Limited & Co. KG; "Pandora" is a trademark of Pandora Media, LLC; "Discord" is a trademark of Discord Inc.; "Last.fm" is a trademark of Last.fm Ltd.

---

## Install notes

### Windows

Download the `.msi` and run it.

- Installs for your Windows user only (no administrator rights) into `%LOCALAPPDATA%\Programs\Soranix`, with Start menu and Desktop shortcuts.
- The MSI isn't code-signed, so SmartScreen may say "Unknown publisher" the first time: **More info > Run anyway**.
- A newer MSI upgrades the installed copy. Uninstalling keeps your login and settings (`%APPDATA%\Soranix`).
- **Updates:** from version 1.0.327 on, Soranix checks this repo's Releases twice a day and **asks before installing** anything. When you press **Install**, it downloads the new MSI, checks its SHA-256 fingerprint against the one published with the release, then closes, updates and starts again. **Settings > Check for updates** checks right away.

### Mac (test build)

1. Open the `.dmg` and drag **Soranix** to **Applications**.
2. The app isn't signed by Apple yet, so run this once in Terminal:
   ```
   xattr -cr /Applications/Soranix.app
   ```

### Linux (test build)

- **.deb** (Ubuntu, Debian, Mint): install it with
  ```
  sudo apt install ./soranix_<version>_amd64.deb
  ```
  then open Soranix from your app menu.
- **AppImage** (other distributions): make it executable and run it. On Ubuntu 24.04 or newer it may need `--no-sandbox`:
  ```
  chmod +x Soranix-<version>-x86_64.AppImage
  ./Soranix-<version>-x86_64.AppImage --no-sandbox
  ```
- On Wayland desktops Soranix runs through XWayland, because its see-through windows need X11.
- **Tiling desktops** (Hyprland, niri, Sway): Soranix is one normal window there, with its windows inside, and runs on Wayland itself. **Settings > Look and windows > Everything in one window** turns it on or off on any Linux desktop.
- **Open with Soranix** in the file manager plays music files. In a terminal: `soranix song.mp3 ~/Music/Album` plays them, `soranix --enqueue song.mp3` adds them to the playlist window.

### Portable mode

On Windows, unpack `Soranix-<version>-portable.zip` from [Releases](https://github.com/mixooo/Soranix/releases) and start `Soranix.exe` in it. Or make any copy portable: put an empty file called `portable.txt` next to `Soranix.exe` (on a Mac next to `Soranix.app`, on Linux next to the AppImage). Soranix then keeps its logins, settings, downloads and temporary files in a `data` folder there, for a USB drive for example. It starts with fresh settings, and opening with Windows and Spotify links are left out. You still see when there's an update, but you replace the files yourself (keep `data` and `portable.txt`). Windows and macOS lock saved logins to one computer and account, so you sign in again on another one. From source: `node build.js --portable` (add `--skip-vmp` without a castLabs account; Spotify Premium doesn't play then).

### What differs on Mac and Linux

Both have the Windows version's features. A few things work a little differently:

- **Updates:** Soranix tells you about a new version and installs it when you agree. The `.deb` asks for your password.
- **Lower music while someone talks:** on Mac it needs macOS 14.4 or newer, which asks for permission the first time. On Linux it needs `pulseaudio-utils`.
- **Copied music links:** on Mac this is off until you turn it on in Settings > Links.
- **Player buttons:** right-click the Soranix icon in the Dock (Mac) or the taskbar (Linux), instead of the buttons under the Windows taskbar preview.
- **Global hotkeys:** on Linux with Wayland, the desktop may keep them from working in other apps.

Media keys and the system's now-playing controls work on all three.

## One-time setup

**Spotify Free (any account, no setup):** in the library window choose **Spotify Free (no Client ID)** and sign in on Spotify's own page. Your Liked Songs, playlists, podcasts and artists come from Spotify, and the sound comes from YouTube Music. Switch later in **Settings > Spotify mode**.

**Spotify Premium (Spotify's own sound):** Soranix talks to Spotify through **your own** free Spotify developer app:

1. Go to <https://developer.spotify.com/dashboard>, log in and click **Create app**.
   - Name and description: anything you like.
   - **Redirect URI**: `http://127.0.0.1:8888/` (exactly like this, with the `/` at the end), then **Add**. For Soranix for Android, add `https://127.0.0.1/` too (one app can have both). Then **Save**. There's nothing else to tick: older guides mention Web API and Web Playback SDK boxes, which the dashboard no longer has.
2. In the app, open **User Management** and add the name and email of every Spotify account you'll sign in to Soranix with, your own included. Spotify refuses any account that isn't on this list ("The user is not registered for this application", a 403 error).
3. Open the app's **Settings** and copy the **Client ID**.
4. Start Soranix, paste the Client ID in the library window and click **Connect**. You log in on Spotify's own page; Soranix never sees your password. If the page goes straight to **Agree** with an account you didn't mean, click **Not you?** to sign in with another.

Spotify Premium mode needs **Spotify Premium** (Spotify's rule for playback in third-party apps). Without Premium, use Spotify Free above.

<details>
<summary><b>All the other services</b> (most need no setup at all)</summary>

**Local player needs no setup:** pick **Local player**, then **Open folder** or **Open file(s)**, or drop audio files onto Soranix.

**YouTube Music needs no setup:** pick **YouTube Music** when Soranix starts (or click the logo on the player to switch). Sign in with your Google account from the library to get your Liked music and playlists; searching and Discover work without signing in.

**SoundCloud needs no setup either:** pick **SoundCloud**; searching, Discover and playing work right away. For your Likes and playlists, use **Sign in to SoundCloud** in the library: SoundCloud's own sign-in page opens in your browser, which then opens Soranix again. Log out takes Soranix's access away at SoundCloud too. Everyone who isn't signed in shares a daily number of plays, so songs can stop until the next day.

**Radio and TuneIn need no setup:** pick **Radio** or **TuneIn**. No account needed.

**Navidrome:** pick **Navidrome**, then enter your server's address, your user name and password. Works with any Subsonic / OpenSubsonic server. A server with a certificate of its own (self-signed, or Caddy's): Soranix shows the certificate and asks once. The password is never saved: Soranix keeps only a login token, encrypted on your PC.

**Plex:** pick **Plex**, then **Sign in with Plex.tv** in the library. Plex's own page opens in your browser, and Soranix finds your server by itself. You need a Plex Media Server with a Music library. If it isn't found, use **Connect with Server URL & Token** instead.

**Jellyfin:** pick **Jellyfin**, then **Connect to your server** in the library: the address you open Jellyfin with, your user name and password. You need Jellyfin 10.9 or newer. The password is never saved: Soranix keeps only a login token, encrypted on your PC.

**Yandex Music (test):** pick **Yandex Music**, then **Sign in to Yandex Music** in the library. You sign in on Yandex's own page.

**Pandora (test, USA only):** pick **Pandora** with the logo, then **Sign in to Pandora** in the library (your Pandora e-mail and password; free or paid accounts). Pandora is radio: your stations are listed as playlists, **Shuffle (all stations)** plays them all mixed, and **Search** starts a new station from an artist, song or genre (Pandora can't play one song you pick). A station plays on and on: Soranix asks Pandora for the next few songs whenever the list runs low. Right-click a song for **Thumbs up**, **Thumbs down** (it's skipped if it's playing) or **I'm tired of this song**. Pandora asks for your password again every few hours, so Soranix keeps it, locked with the system keyring (Windows' own protection, the Mac Keychain); where there's no keyring nothing is kept and you sign in each time. Pandora only plays from the USA.

**Last.fm (optional):** **Settings (Ctrl+P) > Last.fm > Connect to Last.fm...** explains the steps: make a free Last.fm API account once, paste its API key and shared secret, then allow Soranix on Last.fm's page in your browser.

</details>

## Every feature

Click a line to open it. [The guide](docs/GUIDE.md) shows how to use each one.

<details>
<summary><b>Player and windows</b></summary>

- Main window with 7-segment time, scrolling title, visualizer, volume, balance, seek and the classic transport buttons.
- Windows snap and dock together (also while you resize them), can be resized, rolled up (double-click a title bar) and moved across monitors.
- Sizes: Normal, Medium, Large, or any size: drag the grip in the player's bottom-right corner (it snaps to the sharp sizes when you let go close to one; your own size shows as **Size > Custom**). Optional **Always on top**.
- **Mouse wheel** over the player changes the volume (over the balance slider: the balance).
- Clicks pass through empty space to the apps behind it.
- Windows always open where you can see them: one that would open off-screen or between two monitors opens in the middle of the player's screen.
- Long menus (lots of playlists) scroll by themselves when you hover near their top or bottom edge, or with the mouse wheel.
- **Mini mode**: just the player bar, out of the way.
- **Options menu**: the **O** on the player's left edge opens the main settings, skins, time elapsed / remaining, always on top, double size, repeat and shuffle. The O A I D V letters light up while they're on.
- **Resume where you left off** (Settings): after a restart, press Play and the last song picks up where it stopped.
- **Sound output** (Settings): play on any speakers or headphones, not just Windows' default.
- **Startup sound** (Settings): pick any sound file of your own and Soranix plays it once each time it starts, at your volume and on your sound output, like the intro classic players greeted you with. No sound comes with Soranix. Want the classic Winamp llama intro? It's `demo.mp3` ("Llama Whippin' Intro" by DJ Mike Llama), which came in the program folder of every classic Winamp install; [notpeter/winamp-demo](https://github.com/notpeter/winamp-demo) lists its versions.
- **Song popup** (Settings): a small note with the cover in the corner of the screen when a new song starts.
- **Song on the taskbar button** (Settings): the song's name and progress on Soranix's taskbar button.

</details>

<details>
<summary><b>Languages</b></summary>

- **Settings > Language**: English, Bahasa Melayu, Brazilian Portuguese, Russian or Swedish. The first start follows your system's language.

</details>

<details>
<summary><b>Skins and equalizer</b></summary>

- Winamp skins, classic (`.wsz`) and modern (`.wal`, made for Winamp 3 and 5), and Windows Media Player skins (`.wmz`): drop one in or pick it in the Skin browser. The player, equalizer, playlist, library and every other window follow it. **Soranix (no skin)** goes back.
- **Skin browser** (main menu, or `Alt+S`): go through your skins and see each one before you put it on.
- **Built-in skins:** new installs start with Soranix's own look, no skin. Included: Classic, Classic Amber, Classic Cherry, Classic Emerald, Bento Classified and Nucleo NLog.
- **The logo:** a skin shows its own logo. Turn on **Settings > Soranix's logo on skins** to have Soranix's there, in its service's color (green Spotify, red YouTube Music, orange SoundCloud, light blue Local player, violet Navidrome, orange and black Plex, purple and blue Jellyfin, yellow Yandex Music, mint green Radio, teal TuneIn, blue Pandora). Either way, a click there switches the music service. The library's and Now Playing's buttons wear the skin's colors.
- A 10-band **equalizer** with presets (Classical, Club, Dance, Full Bass and more), in its own window.

</details>

<details>
<summary><b>Visualizer window</b></summary>

- A separate, resizable window with **42 looks**, from Fire bars, Scope and Plasma to Retro grid, Digital rain, Kaleidoscope, City skyline and VU needles.
- ◀ ▶ switch looks, 🎲 picks one at random, and the right-click menu can pick **a new look with every song**.

</details>

<details>
<summary><b>MilkDrop</b></summary>

- The MilkDrop visualizer (Butterchurn) reacts to Soranix's own sound. It runs in its own window or full screen, with a lyrics button on top.
- **Get MilkDrop presets**: search a big online collection of presets from inside Soranix and add the ones you like. Your own classic `.milk` files work too.
- **Favorite presets**: press ☆ (or `F`) on a preset you like. The ▼ next to it lists your favorites, and **Only my favorites** keeps Next, Random and Auto among them.
- The lyrics can show on MilkDrop (the same ones as the lyrics window), and song comments can run along the bottom.

</details>

<details>
<summary><b>Your music</b></summary>

- **Library**: Liked Songs, Recently Played, Top Songs and Top Artists, Saved Albums, followed artists, podcasts, and all your playlists. **Double-click** a playlist in the sidebar to play it.
- **Playlists by other people** (ones you follow, Spotify's own, from search) show their first 100 songs; **Play** plays all of it.
- **Search commands**: type `artist:"Nas"`, `album:"Illmatic"`, `track:"One Love"`, `year:1994` or `year:1990-1999` in the search box, alone or together. The **?** next to it lists them. They work in Spotify, YouTube Music, Navidrome, Plex and the Local player, inside Liked Songs and playlists, and in SoundCloud (artist and track). A year needs results that say one: in YouTube Music, Navidrome and Plex that's the Albums tab. Spotify Premium also has `genre:"hip hop"`, `tag:new`, `tag:hipster` and `isrc:`; those, and years of songs, ask Spotify's Web API.
- **Sort any list**: click a column's name, or **Sort**.
- **Search**: Spotify-wide search. With Liked Songs or a playlist open, the search box searches inside that list instead.
- **Playlist editor** and **Spotify playlists you made**: drag songs up or down to reorder them (saved to Spotify), add and remove songs, create, rename and delete playlists. Your own **SoundCloud playlists** can be reordered the same way.
- **Up Next** and **Queue** windows show what plays next and the songs you queued. Both can be resized.
- **Go to album** (right-click a song): opens the song's album, with Spotify, YouTube Music, Navidrome, Plex and your local files.
- **Similar music after a search**: play a song from Search and a mix of related artists follows it instead of the other search results. Artists are spaced apart, karaoke and instrumental versions are left out, a few of your liked songs are mixed in, recently played songs aren't repeated, and skipping an artist early plays less of them.
- **Artist window**: bio and links (MusicBrainz, Wikipedia), discography, follow and unfollow.
- **Song info** and synced **lyrics** (LRCLIB) in Now Playing.
- Lyrics wrong or missing? **Search** in the lyrics window: type the song and artist, pick the right lyrics, and Soranix keeps your pick for that song. **Earlier / Later** fix the timing.
- **Lyrics themes**: more than 30, such as Sunset, Neon, Karaoke, Synthwave, Matrix, Dracula, Newspaper and Handheld, or follow the skin.
- **Upload lyrics**: if LRCLIB has none for a song, paste them or open an `.lrc` / `.txt` file (plain or synced) and share them on LRCLIB for everyone.
- **Discover new music**: a grid of covers with a mix made for you. **New mix** and **More** each take 20 songs.

</details>

<details>
<summary><b>Spotify Free (no Premium, no Client ID)</b></summary>

- Sign in with any Spotify account, free ones too. Your library, playlists, podcasts, artists and search come from Spotify's web player; each song plays from YouTube Music.
- Each song is matched on YouTube Music by title, artist and length. Wrong one? Song info > **Wrong song? Pick another** fixes it for good.
- Your changes save on Spotify: like and unlike, add songs to a playlist (also by dragging a song onto it), remove songs, drag to reorder, create and delete playlists, save other people's.
- The **crown** button in the library's header switches between Spotify Premium (lit) and Spotify Free in one click, without signing in again.

</details>

<details>
<summary><b>Local player: your own music files</b></summary>

- MP3, FLAC, M4A, OGG / Opus and WAV, with their tags, covers (embedded, or `cover.jpg` / `folder.jpg`) and lyrics (an `.lrc` file next to the song, or lyrics in the file).
- **My music**: All songs, Albums, Artists and your Folders, with the search box filtering them. **Sort** puts them in order by title, artist, album or file name. **+ Add Soranix downloads** adds the songs you downloaded. Added or changed files show up by themselves.
- The equalizer, visualizers and MilkDrop all work, and your files can sit in mixed playlists next to streamed songs. Song info has **Show in folder**.
- Files are only played from folders and files you picked; nothing is sent anywhere.

</details>

<details>
<summary><b>Song comments (YouTube Music and SoundCloud)</b></summary>

- Main menu > **Song comments**: the playing song's comments scroll by like an IRC channel (`[01:23] <name> text`).
- **SoundCloud:** comments appear at their moment in the song, like a live chat, and you can post your own at the current time.
- **YouTube Music:** the video's comments with replies; like them, post your own and subscribe. Times written in a comment jump to that moment.

</details>

<details>
<summary><b>Download and import</b></summary>

- Right-click songs or a playlist > **Download...**: M4A or MP3 with title, artist, album and cover, in a folder named after the playlist, plus an optional `.m3u8`. Spotify songs are matched on YouTube Music; SoundCloud songs can't be downloaded (SoundCloud's rules for apps).
- My lists > **Import...**: open a playlist file (CSV from TuneMyMusic, Exportify, Soundiiz and others). Each song is found on YouTube Music and marked green, yellow or red; save it as a mixed playlist or download it.
- The download tools ([yt-dlp](https://github.com/yt-dlp/yt-dlp) and ffmpeg) aren't included: the first download fetches them from their official releases and checks their fingerprints.

</details>

<details>
<summary><b>YouTube Music (in test)</b></summary>

- Pick a service at start, or switch any time with the logo. The whole skin turns red in YouTube Music mode.
- **Your music services**: the first time Soranix starts (and after an update that adds a service) it asks which services you use. Only those show in Choose your music and in the logo's switch. Change them with a **right-click on the logo** (tick or untick, the list stays open), with **Edit services** in Choose your music, or in **Settings > Music service > Services to show**.
- Same windows and controls: playlist, Up Next, queue, Now Playing, lyrics, mini mode, media keys and hotkeys.
- No ads. Discover (YouTube Music's picks for you), search with All / Songs / Videos / Albums / Artists / Playlists filters, Liked music and your playlists.
- Always the audio version of a song; **Video** in Now Playing shows the music video instead of the cover.
- Lyrics for music videos too: the song and artist are read from the video's title.
- Only the service you use runs, so YouTube Music mode never sends Spotify a request.

</details>

<details>
<summary><b>SoundCloud (in test)</b></summary>

- The skin in SoundCloud orange. Same windows and controls as the other two.
- Search with Tracks / People / Playlists, Discover (a few genres, and songs of the people you follow when you're signed in), your Likes and playlists.
- Right-click a song to like it or add it to one of your SoundCloud playlists; right-click an album, artist or playlist to play, queue or add it without opening it.
- Songs only on SoundCloud Go+ are marked "(Go+)" and skipped. Now Playing names who uploaded the song, with a link to its SoundCloud page.

</details>

<details>
<summary><b>Radio (live stations)</b></summary>

- Tens of thousands of live internet radio stations from [Radio Browser](https://www.radio-browser.info/), a free, open directory. No account needed.
- Search by name, genre or country, or open **Discover**: Top Voted, Most Played, Recently Played, Lo-Fi & Chill, Jazz, Rock, Pop, and News & Talk.
- Keep the ones you like in **Favorite stations**, and put stations in mixed playlists. **By URL** plays a station from its address. The equalizer and visualizers work too.
- Thanks to **zubir2k**.

</details>

<details>
<summary><b>TuneIn (live stations and podcasts)</b></summary>

- TuneIn's own directory: trending, local, music, news and sports stations, or by location and language. Search finds stations and podcasts.
- Shows the song or show on air. Favorite stations are kept on your PC. No account needed.
- It uses a TuneIn service that isn't officially documented, so TuneIn may change it.

</details>

<details>
<summary><b>Pandora (test, USA only)</b></summary>

- Your stations are listed as playlists, and **Shuffle (all stations)** plays them all mixed. Start a new station from an artist, song or genre, or delete one.
- **Thumbs up**, **Thumbs down** and **I'm tired of this song**, on a song's right-click menu.
- New and not tested much with real accounts yet: [tell us how it goes](https://discord.gg/NGJ5wzVEd5).
- Thanks to **jasonkemm**.

</details>

<details>
<summary><b>Yandex Music (test)</b></summary>

- My Wave (with its mood, character and language settings), liked songs, favorite artists and albums, your playlists, search and lyrics. Like songs with the heart.
- It uses a Yandex service that isn't officially documented, and Yandex Music only works in some countries.
- Thanks to **Yodalus**.

</details>

<details>
<summary><b>Jellyfin (your own server)</b></summary>

- Play the music on your own Jellyfin server (10.9 or newer). Same windows and controls as the other services.
- Search, Discover, Favorite songs / albums / artists, and your playlists.
- Lyrics: your server's timed lyrics first, then the usual ways.
- Thanks to **csekri**.

</details>

<details>
<summary><b>Navidrome (your own server)</b></summary>

- Play the music on your own Navidrome (or any Subsonic / OpenSubsonic) server, with the skin in violet. Same windows and controls as the other services.
- Search (songs, albums, artists), Discover (album lists, random songs), albums, artists, Starred songs / albums / artists, and your playlists: create, add, remove, reorder, rename, public / private, delete.
- Star and unstar songs, albums and artists. Plays are scrobbled to your server.
- Lyrics: your server's timed lyrics first, then LRCLIB, then the server's plain lyrics.
- **Download** copies the original file from your server, tags and cover included (no yt-dlp or ffmpeg needed).
- Thanks to **seegerd89**.

</details>

<details>
<summary><b>Plex (your own server)</b></summary>

- Play the music on your own Plex Media Server, with the skin in orange and a half orange, half black logo. Same windows and controls as the other services.
- Search (songs, albums, artists), Discover (recently added, recently played, most played, top rated and random albums), Top rated songs / albums / artists, and your playlists: create, add, remove, reorder, rename, delete.
- Rate songs, albums and artists 5 stars, or clear the rating. Plays count on your server.
- Lyrics: your server's timed lyrics first, then LRCLIB, then the server's plain lyrics.
- **Download** copies the original file from your server (no yt-dlp or ffmpeg needed).
- Thanks to **zubir2k**.

</details>

<details>
<summary><b>Artists (YouTube Music and SoundCloud)</b></summary>

- Clicking an artist opens the artist window with a Wikipedia bio, details and links (MusicBrainz), looked up by name.

</details>

<details>
<summary><b>Discord activity</b></summary>

- The Discord button (in the library's header, with Spotify Premium, YouTube Music and SoundCloud only) shows **"Listening to YouTube Music"** or **"Listening to SoundCloud"** on your Discord profile, with the song, artist, cover and a progress bar. Nothing shows while paused.
- One-time setup in **Settings > Discord activity...**: make a Discord application per service in Discord's Developer Portal (named "YouTube Music" / "SoundCloud", which is what the title shows) and paste its Application ID. For Spotify, Discord already shows your listening by itself when Spotify is connected in Discord.

</details>

<details>
<summary><b>Last.fm scrobbling</b></summary>

- Songs you play on any service are added to your Last.fm profile: "now playing" when a song starts, a scrobble once you've heard half of it (or 4 minutes). Podcasts and songs under 30 seconds don't count. Offline, scrobbles wait and are sent later.

</details>

<details>
<summary><b>Mixed playlists</b></summary>

- The playlist window shows each song in its service's color: Spotify green, YouTube Music red, SoundCloud orange, Plex gold, Navidrome violet, Local player light blue, Pandora blue, Radio mint green. Drag songs in from the library or Discover.
- **MY LISTS** (next to LIST OPTS): your own lists, saved on your PC, with songs from every service (and your own files) side by side.
- When the next song is from another service, Soranix switches over by itself, usually in under a second. Your open windows stay open.

</details>

<details>
<summary><b>Windows integration</b></summary>

- Song, artist and cover in Windows' media flyout and lock screen. Its buttons and your keyboard's media keys control Soranix.
- Previous, Play, Pause, Stop and Next buttons in the taskbar preview.
- Shows in the taskbar and Alt-Tab like any app.

</details>

<details>
<summary><b>Light on your PC</b></summary>

- When Soranix is minimized or in the tray, nothing is drawn and the visualizers stop listening. In our test (Local player, all of Soranix's processes together) it then used about 5 to 8% of **one** processor core while music played, and between 8 and 32% of one core with the player and library open.
- The hidden Spotify web page skips Google's sign-in check and trackers, and closes after a minute without use.
- Memory, all of Soranix's processes together, on Windows: about 280 to 300 MB with the Local player. Services that run a web page behind the scenes need more: with 1.0.347 we measured about 310 MB with SoundCloud and about 450 MB while YouTube Music plays. MilkDrop, big libraries and more open windows add to it.

</details>

<details>
<summary><b>Settings, guide and About</b></summary>

- **Settings** (`Ctrl + P`) has its own window with a search box, and `F1` opens the guide.
- **Text font**: choose the font of the player's text.
- **About** has tabs for Soranix, Credits, Keyboard shortcuts and Version history.

</details>

## Local API

Scripts, home automation and AI agents on the same computer can see what plays and press the player's buttons. It's off until you turn it on in **Settings > Local API**, where you also copy its token.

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

**Settings > Local API > MCP** copies what to paste in your agent, token included:

| Agent | What you get |
|---|---|
| Claude Code | `claude mcp add --transport http soranix http://127.0.0.1:8889/mcp --header "Authorization: Bearer <token>"` |
| GitHub Copilot CLI | `copilot mcp add --transport http --header "Authorization: Bearer <token>" soranix http://127.0.0.1:8889/mcp` |
| Gemini CLI | `gemini mcp add --scope user --transport http --header "Authorization: Bearer <token>" soranix http://127.0.0.1:8889/mcp` |
| Codex | Lines for `~/.codex/config.toml` (`[mcp_servers.soranix]`, `url`, `http_headers`) |
| VS Code, Cursor and others | A `"soranix"` entry (`type`, `url`, `headers`) for `servers` in VS Code's `mcp.json`, or `mcpServers` elsewhere |

Soranix must be running with the local API on. It answers MCP clients of the 2026-07-28 revision and older ones that start with `initialize`. A new token means pasting the setup again.

## Keyboard shortcuts

| Action | Keys |
|---|---|
| Play / pause | `Space` |
| Next / previous track | `Ctrl + →` / `Ctrl + ←` |
| Shuffle / repeat | `Ctrl + S` / `Ctrl + R` |
| Volume up / down | `Ctrl + ↑` / `Ctrl + ↓` (or `↑` / `↓`) |
| Mute / unmute | `Ctrl + Shift + ↓` |
| Volume with the mouse | Mouse wheel over the player |
| Seek 5 seconds | `←` / `→` |
| Search Spotify | `Ctrl + K` or `Ctrl + L` |
| Search inside the open playlist or Liked Songs | `Ctrl + F` |
| Create a new playlist | `Ctrl + N` |
| Back / forward in the library | `Alt + ←` / `Alt + →` |
| Settings | `Ctrl + P` |
| Time elapsed / remaining | `Ctrl + T` |
| Double size | `Ctrl + D` |
| Classic keys | `Z` previous, `X` play, `C` pause, `V` stop, `B` next, `S` shuffle, `R` repeat, `L` library |

While you're typing in a box (search, a playlist name, a dialog), keys go to the box. The only exceptions are `Ctrl + K`, `Ctrl + L` and `Ctrl + F`, which just move you to the search box.

## Built to avoid Spotify's cooldowns

Spotify apps in developer mode get blocked for an hour or more when they ask too often. Soranix is designed to ask as rarely as possible:

- **Saved copies on your PC.** Playlists are saved together with Spotify's version stamp, so a playlist only downloads again when it actually changed. Albums, artists, search results, top lists and song details are saved too, each for as long as it makes sense.
- **One request line.** Requests go out a few at a time with small gaps. Big jobs run slowest. When Spotify asks to wait, Soranix waits exactly as long as Spotify says (the `Retry-After` header) and pauses only that kind of request.
- **Safe limits.** Kinds of request that Spotify blocks for long periods are counted. Past a safe number per half hour, Soranix uses its saved copy or another route (Search) before Spotify would block.
- **No wasted requests.** Up Next is worked out locally. The playlist list refreshes every 30 minutes, checks its first page before fetching the rest, and pauses while you're away. Your own changes update the saved copies directly instead of downloading again.
- **Still usable during a block.** Saved playlists, albums and artists keep opening while Spotify makes you wait.

Saved copies take very little space (well under 1 MB for a typical library). Anything unused for 60 days is cleaned up automatically, and **Settings > Clear cache** empties it all.

## Spotify's limits (not bugs)

- **Playlists by other people:** since February 2026, Spotify only lets apps list the songs of playlists you made or collaborate on. For other public playlists, Soranix reads their first 100 songs from Spotify's public embed player instead (no album names or covers there); **Play** still plays all of it. Other people's private playlists can't be listed.
- **Search results:** Spotify gives apps like this 10 at a time. Soranix puts 25 together; **More** adds the next 25.
- **Accounts:** development-mode Spotify apps work for the owner plus up to 5 users added in User Management.
- **Genres:** Spotify no longer gives apps genres or related artists, so the similar-music mix gets related artists from Deezer's free public API (only the artist's name is sent).

## Troubleshooting

- **White flashing:** Soranix draws its windows with your graphics card, which some older or buggy graphics drivers can't handle. Choose **Settings > Hardware acceleration > Always off** and restart. **Automatic** (the default) already turns it off on very old drivers, and after Soranix's graphics part crashes twice. With it off, everything still works; MilkDrop runs slower.

## Privacy

- Your login and settings stay on your PC (`%APPDATA%\Soranix`). The only server of Soranix's own is a small one for SoundCloud (below).
- The visualizers analyse Soranix's own sound locally. Nothing is recorded or sent anywhere.
- Outside Spotify (and Last.fm, if you connect it), Soranix only contacts public music databases: LRCLIB (lyrics), MusicBrainz and Wikipedia (artist info) and Deezer (related artists). It sends them song or artist names only.
- In YouTube Music mode, Soranix plays through YouTube Music's own website in a hidden window, signed in with your Google account (if you sign in). Lyrics there also come from a public lyrics service, looked up by the song's YouTube ID.
- In SoundCloud mode, Soranix uses SoundCloud's official API. Not signed in, your searches and the songs you play are asked through a small server of Soranix's, which holds the app's key and saves nothing about you. Signed in, Soranix asks SoundCloud directly with your own token; that server only finishes and renews the sign-in. The token is kept encrypted on your PC. What SoundCloud answers isn't kept on disk.
- The Discord activity is only sent to the Discord app on your PC (its local connection), and only while it's on and something plays.
- Last.fm, only if you connect it: the song, artist, album, length and time you played it, sent to Last.fm with your Last.fm login. Your Last.fm API key and login stay on your PC.
- Songs of other people's Spotify playlists come from Spotify's public embed player page (open.spotify.com/embed); nothing about you is sent with it.
- Spotify Free signs in on open.spotify.com in a hidden Soranix window, with Spotify's own sign-in page (Soranix never sees your password). Your library is read there, and each song is looked up on YouTube Music by its title and artist.
- The Local player reads only the folders and files you pick, and makes no requests at all (lyrics fall back to LRCLIB only when a song has no `.lrc` or lyrics of its own).
- Plex talks to your own server, and to plex.tv to sign you in and find it. Soranix never sees your password: only the server's address, your name and a login token are saved, encrypted with your system's own protection.
- Yandex Music talks only to Yandex, through the same unofficial API other open-source Yandex Music players use, so Yandex may change it. You sign in on Yandex's own page; Soranix keeps the token it gives, encrypted on your PC where the system allows it, and sends it only to Yandex.
- Pandora talks only to Pandora (tuner.pandora.com and its song links), through the same API Pandora's Android app uses, as open-source Pandora players like pianobar do. Your e-mail and password are kept only locked with the system keyring, and only sent to Pandora.
- TuneIn mode asks TuneIn's servers for stations and podcasts (what you browse, search and play), then plays the station's own stream. Your favorites stay on your PC.
- Radio asks Radio Browser's public servers for stations (what you search, and a station's ID when you play it), then plays the station's own stream. Your favorite stations stay on your PC.
- Navidrome talks only to the server you enter. Your password is never saved: only the server, user name and a login token (salt + hash), encrypted with Windows' own protection.
- Song comments are read from the playing song's YouTube or SoundCloud page. Likes and posts are only sent when you press them, with your own account.
- Downloads: the first one fetches yt-dlp and ffmpeg from their official GitHub releases; songs then come from YouTube Music.

## Building from source

Needs Node.js, plus a free [castLabs EVS](https://github.com/castlabs/electron-releases/wiki/EVS) account to VMP-sign the app (Spotify's DRM refuses to play in unsigned builds). **[docs/SIGNING.md](docs/SIGNING.md)** explains how to make the account and sign on Windows, Mac and GitHub Actions.

```powershell
npm install
node build.js                                                      # release\Soranix\Soranix.exe
powershell -ExecutionPolicy Bypass -File installer\build-msi.ps1   # dist\Soranix-<version>.msi (needs WiX 3 in tools\wix3)
```

- `npm start` runs the app straight from the source folder.
- `node build.js --portable` builds a [portable](#portable-mode) copy; `--skip-vmp` skips the signing.
- `powershell -ExecutionPolicy Bypass -File publish.ps1 -NotesFile notes.md` publishes a release in one step. It raises the version, builds the exe and MSI, writes the MSI's `.sha256` fingerprint, pushes, and creates the GitHub release that installed copies update from.
- **Build Windows MSI** (Actions > Run workflow) builds the exe, the MSI and the portable zip, each with its `.sha256`. Tick **release** to also publish them as the GitHub release of the version in `package.json` (a new version, signed, from `main`; the notes come from `notes.md` if it names that version). Without the EVS secrets (see Mac and Linux below) the build isn't signed, so Spotify won't play in it.
- Set `SORANIX_DEBUG=1` to open remote debugging on port 9229.

**Mac and Linux:** GitHub Actions builds them (Actions > **Build Mac & Linux** > Run workflow). Tick **Also publish a GitHub Release** to add the `.deb` and AppImage files (and the `.dmg` files, if you also tick **Build for Mac too**) to this version's release. For Spotify to play on Mac, add the castLabs EVS account as the repository secrets `EVS_ACCOUNT_NAME` and `EVS_PASSWD`. On a Mac or Linux machine you can also build locally:

```bash
npm ci
npx electron-builder@26.18.0 --linux   # files land in dist/
# Mac, signed for Spotify with your castLabs login (see docs/SIGNING.md); run it in a Terminal window
VMP_SIGN=1 PYTHON=~/.evs/bin/python npx electron-builder@26.18.0 --mac --publish never
```

A local Mac build also needs the voice-chat helper built once (the workflow does this itself):

```bash
for a in arm64 x86_64; do swiftc -O -target $a-apple-macos14.4 helpers/voice.swift -o voice-$a; done
lipo -create voice-arm64 voice-x86_64 -output helpers/voice-mac && rm voice-arm64 voice-x86_64
```

**Packaging Soranix for a Linux distribution:** put an empty file named `package-manager` next to `main.js` (in `resources/app`). Soranix then leaves updates to the package manager: it doesn't check GitHub for new versions, and Settings says so.

<details>
<summary><b>Project layout</b></summary>

| Path | What it is |
|---|---|
| `main.js` | Electron main process: windows, the built-in local server on `127.0.0.1:8888`, taskbar buttons |
| `preload.js` | The bridge between the page and Windows |
| `app.js` | The player: Spotify login (PKCE), playback, library, request queue, saved copies |
| `ytm.js` | YouTube Music and SoundCloud modes: service picker, color themes, library, search, Discover, playback (SoundCloud streams via hls.js in `vendor/`) |
| `ytm-bridge.js`, `ytm-preload.js` | Run inside the hidden YouTube Music window: player control, YouTube Music's own API, ad removal |
| `spf.js`, `spw-preload.js` | Spotify Free: the library through the hidden open.spotify.com web session, sound from YouTube Music |
| `local.js`, `local-tags.js` | Local player: My music, playback of your files, and the tag / cover / lyrics reader |
| `navidrome.js`, `navidrome-main.js` | Navidrome: the player side, and the Subsonic client in the main process |
| `server-trust.js` | Your own server's certificate (Navidrome, Jellyfin): asks before trusting one no authority signed |
| `open-files.js` | Music files and folders Soranix is started with |
| `plex.js`, `plex-main.js` | Plex: the player side, and the Plex client in the main process |
| `pandora.js`, `pandora-main.js` | Pandora: stations in the player, and Pandora's JSON API (login, Blowfish, playlists) in the main process |
| `tunein.js`, `tunein-main.js` | TuneIn: stations and podcasts in the player, and TuneIn's directory in the main process |
| `soundcloud-main.js` | SoundCloud: its official API, sign-in (OAuth with PKCE), likes, playlists and streams, in the main process |
| `radio.js`, `radio-main.js` | Radio: stations in the player, and the Radio Browser client in the main process |
| `api.js`, `api-main.js` | Local API: the player's answers, and the server on `127.0.0.1:8889` |
| `mcp-main.js` | Local API for AI agents: the MCP server on `127.0.0.1:8889/mcp`, and the setups it copies |
| `i18n.js`, `locales/` | The languages ([how to add one](#languages-and-translations)) |
| `eq-frame.js` | The equalizer and the sound output, inside the player that makes the sound |
| `versions.js` | The version history in the About window |
| `skins/` | The built-in skins and their credits |
| `chat.js` | Song comments in IRC style (SoundCloud and YouTube Music) |
| `downloads.js`, `import-dl.js` | Downloads (yt-dlp and ffmpeg) and playlist import |
| `index.html`, `style.css` | Windows and theme |
| `windows-audio.js` | Windows: left/right balance, lower music while someone talks (through [koffi](https://koffi.dev)) |
| `skin-browser.js` | The Skin browser window: a picture of every skin, and Apply |
| `skin.js`, `skin-windows.js`, `skin-parts.js` | Classic Winamp skins (.wsz): reads them and dresses every window |
| `wal.js` | Modern Winamp skins (.wal): their layout, and their scripts, run boxed in (no files, no network) |
| `wmz.js`, `wmz-script.js` | Windows Media Player skins (.wmz): their windows, moving pictures and scripts, boxed in the same way |
| `link-watch.js` | Notices copied music links |
| `search-commands.js` | Search commands (`artist:"Name"`, `year:1994`...) in every service |
| `display-layout.js` | Where the see-through layer goes and where the page thinks the monitors are, also with different sizes and scales |
| `installer/` | WiX installer definition and build script |
| `electron-builder.yml`, `scripts/vmp-sign.js` | Mac and Linux packaging, and castLabs signing for Mac ([docs/SIGNING.md](docs/SIGNING.md)) |
| `.github/workflows/` | The GitHub Actions builds: the Windows MSI, and Mac and Linux |
| `mac-linux.js`, `helpers/voice.swift` | Mac and Linux versions of what `windows-audio.js` and the registry do on Windows |
| `scripts/smoke-test.js`, `scripts/feature-test.js` | Start the Mac and Linux builds on GitHub and try their features |
| `icons/` | App icons and the scripts that make them |

</details>

## Credits

Electron ([castLabs build with Widevine](https://github.com/castlabs/electron-releases), MIT), [Butterchurn](https://github.com/jberg/butterchurn) and Butterchurn presets (MIT), [milkdrop-preset-converter](https://github.com/jberg/milkdrop-preset-converter) by Jordan Berg (MIT), [hls.js](https://github.com/video-dev/hls.js) (Apache 2.0), [koffi](https://koffi.dev) (MIT), [LRCLIB](https://lrclib.net), [MusicBrainz](https://musicbrainz.org), Wikipedia, Deezer API, [Radio Browser](https://www.radio-browser.info/), [Last.fm API](https://www.last.fm/api). Downloads use [yt-dlp](https://github.com/yt-dlp/yt-dlp) (Unlicense) and [FFmpeg](https://ffmpeg.org) (GPL), fetched on first use and not shipped with Soranix. Text fonts: Audiowide, Orbitron, Fredoka, Comic Neue, VT323, Exo 2, Righteous and Varela Round (SIL Open Font License).

Built-in skins: Classic in four colors, Bento Classified by [Victhor](https://victhor.deviantart.com/) and Nucleo NLog. All rights stay with their authors; see [skins/CREDITS.txt](skins/CREDITS.txt).

Thanks to everyone who helped build Soranix:

- **[mixooo](https://github.com/mixooo)**: made Soranix
- **[jasonkemm](https://github.com/jasonkemm)**: Soranix for Android, Pandora, TuneIn, Favorites and Recent, startup sound, skinned window frames, and many fixes
- **[brandonpierce](https://github.com/brandonpierce)**: Mac fixes, the Windows build on GitHub, FLAC and download fixes, skin colours
- **[zubir2k](https://github.com/zubir2k)**: Plex, Radio, portable mode, Bahasa Melayu, Local API additions
- **[UsefAyman](https://github.com/UsefAyman)**: the first Mac and Linux builds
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

## License

[MIT](LICENSE). Use it, change it, share it; keep the copyright notice and license text with it.

This software is provided "as is", without warranty of any kind.

## Languages and translations

Soranix uses English strings as its source text and as the fallback when a locale file or an individual translation is missing. The first run follows the system language when a matching catalog exists. You can change the language under **Settings > Language**; the choice is saved on this computer and also applies to the tray and taskbar controls.

Each translation is a JSON object in `locales/<code>.json`. Its keys are English source strings; values are translated text. `@values` contains translations for dynamic text inserted into a sentence. A `*|Songs` entry applies anywhere; a key such as `Added __I18N_0__ song__I18N_1__ to the playlist window.#1=s` translates a value only in that template and placeholder. `scripts/i18n-atoms.json` lists the required entries. To add a language, add its native name and language code to `locales/languages.json`, create `locales/<code>.json`, and translate both the normal strings and `@values`. Keep `__I18N_0__`-style placeholders exactly as written. The renderer and native shell both load the selected catalog; a missing locale file or source entry falls back to English. A regional system locale such as `sv-SE` uses `sv.json` when no `sv-se.json` catalog is listed.

`npm run i18n:check` checks source-string coverage, locale files, interpolation placeholders, and the Swedish rule against three identical letters in a row when a Swedish catalog is present. `python3 scripts/update-i18n-source.py` refreshes the source-string inventory after UI text changes. Texts it can't find by itself (names kept in lists, sentences put together in pieces) go in `scripts/i18n-extra-strings.json`. Run it after adding visible strings, then fill the new keys in each locale catalog.
