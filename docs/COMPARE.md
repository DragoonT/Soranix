# Soranix (Rust) BETA next to Soranix (Electron) 1.0.351

Compared on 2026-12-25 by reading the code of both, not their READMEs. "There" means the code does it, also when the way to it is a little different. Nobody counted what people use, so the order of the gaps is a judgement: does it touch playing music, is it on in a new install, how many services does it concern, how deep in a menu is it.

## Progress on this branch

Yandex Music, YouTube Music autoplay, thumbs and adding to playlists, single-song removal from My music, Spotify artist following, skin cursors, live YouTube links, playlist sorting, the MilkDrop preset browser and comments, playlist pins, asking for the service at startup, MilkDrop `.json` files, and copying Spotify URIs are implemented. Album lists can sort by release year when present. Settings search now includes nested settings and descriptions in both languages. There is also a local crash log.

The Rust beta now sorts by the date added (own files, Spotify, SoundCloud likes, Jellyfin, Navidrome, Plex, Yandex Music), can change collaboration on owned playlists, and includes an offline history for Rust versions 1.0.349 and 1.0.350. MilkDrop can span two touching displays at the same scale on Windows and X11. The library uses the selected language for more of its controls. Request counts and cache lifetimes are in [REQUESTS.md](REQUESTS.md).

Still open are display arrangements outside the MilkDrop span described above, a combined Linux window, SoundCloud sign-in on Linux, and a Mac download.

## What was missing at the start, most noticed first

| # | Feature | Electron | Rust | What is missing |
|---|---|---|---|---|
| 1 | Yandex Music | My Wave, likes, artists, albums, playlists, search, lyrics | Missing | The whole service |
| 2 | Music goes on when your own songs are done (YouTube Music) | YouTube Music's own picks follow | Partly: only after a song from a search (`similar.rs`) | The same at the end of a playlist or an album |
| 3 | Thumbs up and down on YouTube Music | In a song's menu and in Now Playing | Missing: "Add to favorites" stays on this computer (`library.rs`, `like_items`) | Saving to Liked Music, and thumbs down |
| 4 | Add songs to your YouTube Music playlists | Song menu > Add to YouTube Music playlist | Missing. Changing the order is there (`ytm.rs`, `rearrange`) | Adding songs |
| 5 | Sort lists | Title, artist, album, time, year, date added and more; a third click gives the list's own order | Partly: title, artist, album, time | Year, date added, the way back to the own order |
| 6 | Take one song out of My music | Song menu > Remove from My music | Partly: whole folders only (`local.rs`, `folder_menu`) | Single songs |
| 7 | Follow an artist (Spotify) | Button in the artist window | Missing | Follow and unfollow |
| 8 | The skin's own mouse cursors | A setting, off at first | Missing: cursor files are skipped (`skin/read.rs`) | All of it |
| 9 | Links to YouTube live videos (`youtube.com/live/...`) | Play | Missing (`links.rs`) | That form of address |
| 10 | Playlist window: sort by album, time or service | MISC button | Partly: title, artist, file name (`controls.rs`) | Those three |
| 11 | More MilkDrop presets | 245 built in; try, add, add all | Partly: 62 built in, 1,700 to get one by one (`milk/more.rs`) | Trying without keeping, add all, opening the folder |
| 12 | MilkDrop: comments on the picture | A setting | Missing (the Visualizer window has it) | On MilkDrop |
| 13 | MilkDrop over two screens | Full screen (2 screens) | Missing | All of it |
| 14 | Pin a playlist to the top of the list | Playlist menu | Missing | All of it |
| 15 | Spotify: collaborative playlists | Make collaborative, stop | Missing | All of it |
| 16 | Ask for the service at every start | A setting | Partly: asks the first time only | The setting |
| 17 | Your own `.json` presets for MilkDrop | Drop or load | Partly: `.milk` files only | `.json` |
| 18 | Version history in About | A tab with all versions | Partly: this version's news (`about.rs`) | The older ones |
| 19 | Linux: everything in one window (Hyprland, niri, Sway) | A setting | Missing | All of it |
| 20 | Linux: sign in to SoundCloud | There | Missing | Sign-in; playing works |
| 21 | Mac | Test build | Builds from source, no download | A download |
| 22 | Copy Spotify URI | Song menu > Share | Partly: the link can be copied | The `spotify:` form |

Not gaps, because they belong to how the Electron version is built: "Hardware acceleration" and "Spotify web session".

## What both have

| Area | Electron | Rust | Where in the Rust code |
|---|---|---|---|
| Spotify Free and Premium | There | There | `spotify.rs`, `spotify_auth.rs`, `librespot_player.rs`, `soloist.rs` |
| YouTube Music: search, Discover, sign-in, Liked Music, playlists, albums | There | There | `ytm.rs`, `yt_login.rs` |
| SoundCloud, with comments | There | There (sign-in on Windows) | `soundcloud.rs`, `comments.rs` |
| Radio, TuneIn | There | There | `radio.rs`, `tunein.rs` |
| Pandora: stations, thumbs, "tired of this song" | There | There | `pandora.rs`, `items.rs` |
| Plex, Navidrome, Jellyfin: stars, playlists, lyrics, play counts | There | There | `plex.rs`, `navidrome.rs`, `jellyfin.rs` |
| Local files: tags, albums, folders that are watched | There | There | `local.rs`, `local_tags.rs` |
| Mixed playlists, Favorites from every service, saved to a file | There | There | `mixes.rs`, `kept.rs` |
| Queue, shuffle, repeat, sleep timer, resume | There | There | `queue.rs`, `controls.rs` |
| Search words (`artist:`, `album:`, `track:`, `year:`) | There | There | `searchcmd.rs` |
| Pasted, dropped and copied links | There | There, but see 9 | `links.rs` |
| Similar music after a searched song | There | There | `similar.rs` |
| Artist window, song info | There | There | `artist.rs`, `song_info.rs` |
| Lyrics: search, timing, sync, themes, upload | There | There | `lyrics/` |
| Music video, song comments | There | There | `now.rs`, `comments/` |
| Equalizer: presets, own presets, one for each song | There | There | `equalizer.rs` |
| 42 visualizers, a new look with every song, the skin's colours | There | There | `visual.rs`, `visual/more.rs` |
| MilkDrop: favorites, full screen, lyrics, `.milk` files | There | There | `milk/` |
| Skins `.wsz`, `.wal`, `.wmz`, and the Skin browser | There | There | `skin/`, `skin_browser.rs` |
| Sizes, docking, rolling up, mini mode, always on top | There | There | `dock.rs`, `resize.rs`, `group.rs` |
| Downloads and playlist import | There | There | `download/`, `import.rs` |
| Tray, media keys, hotkeys, taskbar buttons, song popup | There | There | `integration.rs`, `win.rs`, `osd.rs` |
| Sound output, startup sound, quieter while friends talk | There | There | `outputs.rs`, `jingle.rs` |
| Discord, Last.fm | There | There | `social.rs` |
| Local API and MCP | There | There | `api_server.rs`, `mcp.rs` |
| Settings with a search box, guide on F1, five languages | There | There | `settings.rs`, `guide.rs`, `popup.rs` |
| Updates that are checked before they are installed, portable mode | There | There | `update.rs`, `mod.rs` |

## Only in the Rust version

| Feature | Where |
|---|---|
| Every service has its own equalizer | `equalizer.rs` |
| Played songs are kept, and start faster the second time | `cache.rs`, `kept_song` |
| No web page behind the scenes, and a smaller download | |
