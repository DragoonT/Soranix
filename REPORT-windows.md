# Report: the review findings (.sxnotes/FINDINGS.md), checked and fixed

46 findings: 21 REAL and fixed, 7 REAL but left, 14 NOT REAL, 4 not checked (main.js).

**Not seen in the running app.** Soranix was not started. The fixes are checked with tests and by reading the code. Please do the list at the end before a release.

## Guesses

1. With shuffle on, REM in PL (Up Next) now removes the song. You may have wanted only a message.
2. When a song is in there twice, REM takes one copy, so the song still shows until you press REM again. Nothing on screen says so.
3. A playlist saved before this update is downloaded once more when you open it, so it can be sorted by year and date added. That is one extra request per playlist, once (longer lists load the rest with More, as always).
4. Skins with a playlist picture 276 to 279 pixels wide exist. All six bundled ones are 280.
5. app4-2: that MusicBrainz refuses names with quotes. It answered "busy" every time, so this isn't confirmed.

## Every finding

Named by its section and number in FINDINGS.md.

### app.js
- **app0-1** queued song that is also in the playing list, played from the wrong place: REAL and fixed. It is played from the queue, and the list goes on where it was.
- **app0-2** REM takes out every copy: REAL and fixed. It takes one: the queued copy, else the next one in the list.
- **app0-3** REM does nothing with shuffle on or on Spotify Free: REAL and fixed. It removes the song there too.
- **app0-4** the same as app0-1 on Spotify Free: REAL and fixed, together with app0-1.
- **app0-5** "Save playlist window" saves wrong things in Up Next: NOT REAL. Every row there is a track, and `mixNew` keeps only tracks.
- **app0-6** "Save playlist window" stays grey: REAL and fixed. It follows the songs in PL.
- **app1-1** saved playlists lack the year and the date added: REAL and fixed (guess 3). Liked Songs is left: it renews itself within 30 minutes.
- **app1-2** Shift-click after searching in a list selects nothing: REAL and fixed.
- **app1-3** dragging a column's edge sorts the list: NOT REAL. The click goes to the edge, which is ignored (tried in a test page in Edge).
- **app2-1** PL's right-click menu can change the mixed playlist open in the library: REAL and fixed.
- **app2-2** a menu in columns that is still too tall breaks: REAL but left. Only the theme and visualizer menus have columns, and they fit unless the screen is very small.
- **app2-3** Play in that menu throws away the rest of Up Next: REAL and fixed. It does the same as a double-click.
- **app2-4** button letters blur on another monitor: NOT REAL in the app. A new scale changes the layer's size, so `resize` fires.
- **app4-1** Shift-click uses an old place after Up Next moved on: REAL and fixed.
- **app4-2** artists with quotes in their name are asked for again every time: REAL but left. You only pay with repeat requests, and the cause isn't confirmed (guess 5).
- **app5-1** links after a bracket or quote turn into capitals: REAL and fixed.

### settings-win.js and list-sort.js
- **list-1** a label with two brackets is cut in the wrong place: REAL and fixed. Only the last bracket is the note. That a bracket moves under the name is meant that way.
- **list-2** a long submenu jumps back to the top: NOT REAL. It doesn't scroll itself; the list around it does, and that place is kept.
- **list-3** the keyboard loses its place in a submenu: REAL and fixed.
- **list-4** the keyboard loses its place in the groups on the left: REAL and fixed.
- **list-5** a second click on a slow submenu: REAL but left. Both clicks open it, so it ends up open.
- **list-6** among equals, songs without an album or track number come first: REAL and fixed. They go last.
- **list-7** two sort clicks while a list loads: REAL but left. There is no second download, only one jump to the top.
- **list-8** sort arrows pile up: NOT REAL. The table's head is made new right before.

### main.js, local-tags.js, local.js
- **main0-1** (local-tags.js) the cover answers are never kept: NOT REAL. `readTags` passes `covers` on.
- **main0-2** dropped folder without music: not checked, main.js was reviewed already.
- **main0-3** `onBeforeSendHeaders` replaces another listener: not checked, main.js was reviewed already.
- **main0-4** folders changed during a scan: not checked, main.js was reviewed already.
- **main0-5** Google's refusal in the address's query: not checked, main.js was reviewed already.
- **main1-1** (local.js) added songs are lost after a restart: NOT REAL. `renderPL()` saves the list, and `savePL` doesn't exist.

### Skins
- **skinwin0-1** an animated cursor never stops: REAL and fixed.
- **skinwin0-2** some dialogs are missed by the title letters: NOT REAL. Every dialog sits inside a `.dlg-back`, so it is found.
- **skinwin0-3** a letter sheet with nothing after the Z is refused: REAL but left. No bundled skin is like that, and the title then only uses the normal font.
- **skinwin1-1** a selected song under the mouse can't be read: REAL and fixed.
- **skinwin1-2** a selected song that is playing can't be read: REAL and fixed. It isn't bold while selected, like songs with a service colour.
- **skinwin1-3** the skin's edge reaches the other lyrics themes: REAL but left. Fixed alone it could look worse, because skin.js:609 also puts the skin's background there. It needs eyes on the screen.
- **skinwin1-4** the Skin lyrics theme is missed when its class is on the window: NOT REAL. The class is always on `.lyr-body`, inside the window.
- **skinwin1-5** unreadable text in three lists: REAL for one, and fixed: "Pick YouTube Music audio". The lyrics search and About already get the skin's background.
- **skin0-1** a playlist picture without a grip loses its bottom: NOT REAL. It is meant that way, and a test says so.
- **skin0-2** pictures 276 to 279 wide are refused: REAL and fixed (guess 4).
- **skin0-3** the "Frame the other windows" switch can bring an old skin back: REAL but left. You'd have to pick another skin in the moment the first is still being read.

### viz-more.js and ytm.js
- **viz0-1** the Spiral is cut off in a nearly square window: REAL and fixed.
- **ytm0-1** the Player lyrics theme stays green: NOT REAL. What it takes from the default follows the service's colour.
- **ytm0-2** switching service can hang: NOT REAL. What it waits for can't fail, and it waits 300 ms at most.
- **ytm0-3** mixed style rules get the wrong prefix: NOT REAL. No rule in style.css mixes them.
- **ytm1-1** a click on a sorted card opens the wrong one: NOT REAL. Each card carries its place in the unsorted list.

## Changed without a finding

- **`jumpQueue`** (double-click in the Queue window) plays the song with the Local player's own queue, or Spotify Free's. Before, the Local player sent it to the YouTube Music window, and Spotify Free skipped ahead song by song. The fix for app0-1 needs this.

## Noticed, not touched

- The right-click menus of the **Up Next and Queue windows** have the bugs of app2-1 and app2-3 too: they can change the mixed playlist open in the library, and Play drops the rest of the list. They pass `{ from: 'lib' }` in `setupUpNext` and `setupQueueWin` (app.js). Double-click in the Up Next window also has the bug of app0-1.
- An old saved playlist still opens from its saved copy while Spotify asked Soranix to wait. If you press More on it after that, it is kept without its first songs' years and dates until the playlist changes.

## Checked

- 321 tests pass (301 before). Every fix has a test that failed before it.
- `node --check` on every root .js: fine. `npm run -s i18n:check`: fine.
- No new text for the user, so no translations.

## Please try

1. PL on Up Next, a song queued twice: REM takes one copy. Again with shuffle on, and on Spotify Free.
2. A mixed playlist open in the library, PL on Up Next: the right-click menu has no "Remove from this mixed playlist", and Play keeps the list.
3. Queue a song that is also in the playing list and double-click it in PL: afterwards the music goes on from where it was. Also in the Local player.
4. With a light skin: a selected song under the mouse, and "Pick YouTube Music audio" in Spotify Free.
5. A skin with animated cursors: move the mouse out of Soranix.
6. Settings with the keyboard: Tab into a submenu, press Enter, and the focus stays on that row.
