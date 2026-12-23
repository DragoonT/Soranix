# Soranix for Android (test)

The Soranix player in an Android app, with a phone and tablet layout. It runs **the same page files the desktop app serves** (copied in at build time, never forked) and, wherever it can, the desktop's own service code. The desktop app is untouched: nothing in this folder is part of its builds.

It's a test build: there's no Play Store release. You install it yourself (below).

## What works

- **Spotify Premium:** Spotify's own sound (Widevine), with your own Client ID, as on the desktop (setup below).
- **Spotify Free:** your Spotify library, the sound from YouTube Music, as on the desktop: Spotify's web player and YouTube Music run in hidden pages behind the player.
- **YouTube Music**, **Pandora** (USA), **Navidrome**, **Plex**, **SoundCloud** (search and play; account sign-in not tested yet).
- **Radio** (radio-browser.info): search by name, genre or country, favourites; plain-http, https and HLS stations. The song on air shows as the song when the station sends it.
- **TuneIn:** live stations and podcasts (search, browse, Favorites), with the song on air as for Radio.
- **Local player:** the music already on the phone (Android's media library).
- **Equalizer, visualizers and MilkDrop** for every service (double-tap MilkDrop for full screen). Spotify Premium's protected sound is measured on the phone's output, after asking for the permission Android needs for that (nothing is recorded).
- **Volume and balance** (balance for every service except Spotify Premium, whose sound can't be panned).
- **Phone and tablet layout:**
  - Upright: the windows stacked at the screen's width; the library, lyrics and MilkDrop open under the player.
  - Sideways: two halves. Hold a window's title bar, then drag it up, down or across; grab bars set Up Next's, the visualizer's and the queue's height.
  - One tap plays, a long-press opens the menu, Back closes what's on top.
- **Skins:** the built-in ones and your own `.wsz`, `.wal` and `.wmz` files (main menu > Skin browser > Load a skin file).
- **Startup sound** (Settings > Startup sound): a sound you pick, played once when Soranix starts.
- **Background playback:** keeps playing with the screen off; the song with its cover on the lock screen and in the notifications; headphone, Bluetooth and car buttons.

**Not yet:** downloads, Last.fm, other people's Spotify playlists' song lists, YouTube Music comments, your own MilkDrop presets, in-app updates, opening Spotify / YouTube Music / SoundCloud links. Desktop-only things (sound output, the tray, always on top...) aren't there.

## Setting up the services

- **Spotify Premium:** in your Spotify developer app (<https://developer.spotify.com/dashboard>, see the main README's one-time setup), add this **Redirect URI** next to the desktop's:

  ```
  https://127.0.0.1/
  ```

  (exactly like this: `https`, no port, the slash at the end). The desktop's `http://127.0.0.1:8888/` stays; one Spotify app can have both. Then paste the Client ID in Soranix's library and sign in. Sign in with your e-mail and password: Google's sign-in refuses apps. Every account you sign in with must be in the app's **User Management**, as on the desktop.
- **Spotify Free, YouTube Music, SoundCloud:** sign in from the library, on the service's own page (it comes to the front; Back returns to the player).
- **Pandora:** your Pandora e-mail and password (Pandora only works in the USA).
- **Navidrome and Plex:** your server's address. A home server's plain `http://` address works.
- **Local player:** Android asks once to let Soranix read the phone's music.
- **Radio, TuneIn:** nothing to set up.

## Install

Needs Android 6 or newer (Spotify Premium needs a phone with Widevine, which nearly all have).

**A ready-made build:** every change to this app is built by GitHub Actions. On the repository's **Actions** tab open the latest **Android tests** run, and under **Artifacts** download **soranix-android-debug** (a zip with `app-debug.apk`; kept 14 days). Copy the `.apk` to the phone and open it; Android asks once to allow installing apps from the app you opened it with (your Files app or browser).

**From your computer** (a build of your own, below, or the downloaded `.apk`):

1. On the phone: **Settings > About phone**, tap **Build number** seven times (Developer options are on), then **Settings > System > Developer options > USB debugging** on.
2. Connect it with a USB cable and allow the computer when the phone asks.
3. Check it's there, then install (`-r` keeps your settings and sign-ins when it's already installed):
   ```
   adb devices
   adb install -r android/app/build/outputs/apk/debug/app-debug.apk
   ```

`adb` comes with the Android SDK (`platform-tools`). The app's version is Soranix's (`package.json`); Android won't install an older version over a newer one, so to go back, uninstall first (that removes its settings and sign-ins).

## Build

Needs:
- **Node.js** 22 or newer
- **Java** 17 or newer (CI uses 21)
- **The Android SDK:** Android Studio, or its command-line tools. Tell the build where it is with `ANDROID_HOME`, or a file `android/local.properties` with `sdk.dir=/path/to/Android/sdk`.

```
cd mobile
npm run apk        # copies the page into the app's assets, builds the debug app:
                   # android/app/build/outputs/apk/debug/app-debug.apk
```

`npm run web` only copies the page: to build or debug from **Android Studio**, open `mobile/android` after it. The page can be inspected from desktop Chrome (`chrome://inspect`) in debug builds.

Only debug builds are set up (signed with Android's debug key); a release build would need a signing key of its own.

## Tests

```
cd mobile
npm test           # the Android page files (Node's own test runner: nothing to install)
npm run test:java  # the Java side (JUnit, Robolectric: Android's classes on the computer)
npm run test:all   # both
npm run coverage   # both, with coverage: the total, and the lines changed since main
```

- `test/`: every Android page file, including the desktop's real `navidrome-main.js`, `radio-main.js`, `tunein-main.js` and `soundcloud-main.js` run through the app's stand-ins; the packed page (every file it names is there); the touch handling and the layout (a small stand-in page, `test/mini-dom.js`).
- `android/app/src/test/`: the audio relay, the native calls the page makes, the page host and its bridge, the hidden pages, the lock screen and notification, the phone's music, the page's web view rules, the song-on-air reader.
- GitHub Actions (`.github/workflows/android-tests.yml`) runs both on every push and pull request that touches the app or the page it packs, builds the app, and reports the coverage as a check: "Coverage: JavaScript n% · Java n% · patch n%" (the patch: the changed lines; under 80% fails).

## How it fits together

| File | What it does |
|---|---|
| `sync-web.js` | Copies the desktop page's files into the app's assets (`android/app/src/main/assets/public`) and adds the Android scripts below |
| `web/android.js` | The phone layout, touch (tap, long-press, Back), the lock-screen player's connection, the startup sound |
| `web/android.css` | The phone layout's styles |
| `web/android-audio.js` | The equalizer, balance and visualizers listen to the player itself (Android can't capture the app's sound) |
| `web/android-node.js` | Runs the desktop's `navidrome-main.js`, `plex-main.js`, `radio-main.js`, `tunein-main.js` and `soundcloud-main.js` in the page, with stand-ins for the Node and Electron pieces they use |
| `web/android-hidden.js` | The hidden pages (Spotify's web player, YouTube Music): the same calls as the desktop's hidden windows |
| `web/android-pandora.js` | Pandora through `pandora-core.js`: Android makes the requests, the Blowfish runs in Java, your login is locked in Android's keystore |
| `web/android-radio.js` | Radio's stations through the relay (HLS piece by piece) |
| `web/android-tunein.js` | TuneIn's stations and episodes through the relay (HLS piece by piece) |
| `web/android-local.js` | The Local player: the phone's music library |
| `web/android-skins.js` | Skins: the built-in ones from the app's `skins`, yours in the app's storage |
| `web/host-bridge.js` | The page's line to Android (what Capacitor's JavaScript was): `window.Capacitor.Plugins.SoranixNative`, `CapacitorHttp` and `App`, added to the page before its own scripts |
| `android/.../PageHost.java` | Owns the player page's web view for the whole process, with its bridge and native calls: the page is the app's, not the screen's, so a media button or the car finds it with Soranix closed |
| `android/.../MainActivity.java` | The screen: it borrows the page while it's on view (layout inside the bars, Back, the background, permission dialogs, the file picker) |
| `android/.../PageBridge.java` | The two-way line between the page and Android: calls, answers and events (a media button pressed before the page listens waits for it) |
| `android/.../NativeHttp.java` | The page's web requests, made by Android (no browser cookie or CORS rules) |
| `android/.../PlayerPageClient.java` | Serves the page's files from the app and sets the web view's rules: Spotify's sign-in coming back, a page that failed to load (`PageRetry.java`), Android stopping the page's process |
| `android/.../NativeApi.java` | What the page asks of Android (the methods marked `@NativeMethod`): Blowfish, the keystore, cookies, the hidden pages, the relay, the meter and equalizer, the lock screen |
| `android/.../AudioRelay.java` | Plays songs and stations on 127.0.0.1 with the header Web Audio needs; only Soranix's page may use it (a secret in every address) |
| `android/.../IcyTitle.java` | The song on air, read from a radio station's stream |
| `android/.../HiddenWebs.java` | The hidden pages: behind the player, not drawn, brought to the front to sign in |
| `android/.../PlaybackService.java` | Keeps playing in the background; the lock-screen / notification player and media buttons; starts the page when a button wakes a closed app |
| `android/.../PhoneMusic.java` | The phone's music library, in the shape the desktop's Local player gets |
| `android/.../OutputMeter.java`, `OutputEq.java` | Spotify Premium's visualizers and equalizer, on the phone's output |
| `coverage-report.js` | The coverage tables and checks (`npm run coverage`, CI) |
| `make-icons.py` | The app icon, notification icon and start screen from `../icons/icon-512.png` (needs Pillow) |
