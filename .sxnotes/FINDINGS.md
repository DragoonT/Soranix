## from the review of app.js-0
1. **File:** `app.js`
   **Line:** `const q = YT.on && !S.now.some(x => x.uri === t.uri) ? QU.items.findIndex(x => x.uri === t.uri) : -1;`
   **What the user does:** With PL in Up Next mode on a `YT.on` service, the user queues a song that also exists anywhere in the current playing list (`S.now`, already played or upcoming), then double-clicks it (or presses Play with it selected) at the top of PL.
   **What goes wrong:** `!S.now.some(x => x.uri === t.uri)` is false, so `q` is `-1` and `plPlay` calls `jumpUpNext(i)` instead of `jumpQueue(q)`. Rather than consuming and playing the queued item, it jumps in `S.now` (leaving the song still in `QU.items` to play again next and moving the playback position in `S.now`).
   **Confidence:** high

2. **File:** `app.js`
   **Line:** `const gone = new Set([...S.plSel].map(i => UPN.items[i]?.uri).filter(Boolean)); if (!gone.size) return;` (with `const left = QU.items.filter(t => !gone.has(t.uri));` and `if (left.length !== QU.items.length) { for (const t of QU.items) if (gone.has(t.uri)) gone.delete(t.uri); QU.items = left; saveQueue(); renderQueue(); }`)
   **What the user does:** With PL in Up Next mode on a local-queue service (`YT.on` or `spfOn()`), the user has duplicate songs in `QU.items`, duplicate songs in `S.now`, or the same song in both `QU.items` and `S.now`; they select a specific row in PL and press REM.
   **What goes wrong:** Because removal matches by URI rather than row index:
   - Selecting one copy of a song queued multiple times removes *all* copies from `QU.items` (and similarly removes all non-current copies from `S.now`).
   - Selecting the `S.now` row of a song that is also in `QU.items` deletes the queued copy from `QU.items` instead and strips its URI from `gone`, leaving the selected `S.now` row untouched. Selecting both copies removes only the `QU.items` copy.
   **Confidence:** high

3. **File:** `app.js`
   **Line:** `if (gone.size && YT.on && !S.shuffle) {`
   **What the user does:** With PL in Up Next mode, either with Shuffle enabled (`S.shuffle`) on a `YT.on` service or while on Spotify Free (`spfOn()` true, which passes `if (!own)`), the user selects an upcoming non-queued song in PL and presses REM.
   **What goes wrong:** The condition is false, so nothing is removed and no message is shown—the selection is cleared and the song stays in the list.
   **Confidence:** high

4. **File:** `app.js`
   **Line:** `const q = YT.on && !S.now.some(x => x.uri === t.uri) ? QU.items.findIndex(x => x.uri === t.uri) : -1;`
   **What the user does:** On Spotify Free (`spfOn()` true, `YT.on` false) with PL in Up Next mode, the user queues a song into `QU.items` and double-clicks it (or presses Play with it selected) in PL.
   **What goes wrong:** Unlike `plUpRemove()` and `plAdd()`, which check `YT.on || (typeof spfOn === 'function' && spfOn())`, `plPlay()` checks only `YT.on`, so `q` is always `-1` and it falls through to `jumpUpNext(i)` instead of `jumpQueue(q)`.
   **Confidence:** medium

5. **File:** `app.js`
   **Line:** `const l = await mixNew(plRows());`
   **What the user does:** With PL in Up Next mode, the user clicks "Save playlist window" in My Playlists while `UPN.items` contains entries that are podcast episodes (`t.episode`), lack `t.uri`, or lack `type: 'track'` (as `pickDrag` in `setupMyLists()` explicitly guards against for `UPN.items`).
   **What goes wrong:** Raw `UPN.items` are passed straight to `mixNew()`. Unless `mixNew()` itself filters `!t.episode`/`t.uri` and normalizes `type: 'track'`, non-track episodes get saved into the playlist and entries without `type: 'track'` are silently dropped by `plAdd()` (`tracks.filter(t => t && t.type === 'track')`) when the saved list is later added or played.
   **Confidence:** medium

6. **File:** `app.js`
   **Line:** `plTitle(); renderPL(false); showWin('pl', true);` (in `setPlMode`, paired with `$('#mx-save').disabled = !plRows().length;` in `renderMyLists`)
   **What the user does:** With My Playlists open while `S.pl` is empty and `UPN.items` is non-empty (or vice versa), the user switches PL mode between "Your own list" and "Up Next".
   **What goes wrong:** `setPlMode()` does not call `renderMyLists()` (and `renderPL()` does not either), leaving the "Save playlist window" button (`#mx-save`) stuck disabled even though PL now has tracks to save.
   **Confidence:** medium

## from the review of app.js-1
1. **Stale cached playlists and Liked Songs miss `yr` and `added` fields**
   - **File:** `app.js`
   - **Exact lines:**
     - `if (c && p.snapshot && c.snapshot === p.snapshot) {` / `return setView({ ...base, rows: c.rows.slice(), next: c.next || null, map: mapItem, pick: j => j, savedAt: c.at });`
     - `if (fresh(full)) return setView({ ...base, rows: full.rows.slice(), next: null, map, pick, savedAt: full.at });` / `if (fresh(first)) return setView({ ...base, rows: first.rows.slice(), next: first.next, map, pick, savedAt: first.at });`
     - `if (c && snap && c.snapshot === snap && !c.next) return c.rows.slice();`
   - **What the user does:** An existing user upgrades to this version, opens a playlist they had already cached whose Spotify `snapshot_id` hasn't changed (or opens Liked Songs before `PL_REFRESH` expires), and sorts by Year or Date Added — or clicks "More" on a partially cached playlist/Liked Songs and then sorts.
   - **What goes wrong:** Neither cache lookup checks a schema version or whether cached rows contain the new `yr`/`added` properties. In `openOwnPlaylist` and `tracksOf`, there is no TTL at all, so unchanged playlists keep returning pre-upgrade cached rows without `yr`/`added` indefinitely, breaking sorting by Year or Date Added. If the cached copy was partial (`c.next` non-null) and the user loads more pages, newly fetched rows have `yr`/`added` while earlier cached rows do not, producing mixed/broken sort results.
   - **Sure:** high

2. **Shift-clicking a row clears selection when `L.anchor` is not in `viewOrder(L.view)`**
   - **File:** `app.js`
   - **Exact line:**
     `if (e.shiftKey && L.anchor >= 0) { const o = viewOrder(L.view), a = o.indexOf(i), b = o.indexOf(L.anchor); L.sel = new Set(o.slice(Math.min(a, b), Math.max(a, b) + 1)); }`
   - **What the user does:** Clicks a row in a list (setting `L.anchor`), then filters the list in-place or removes rows so that `L.anchor` is no longer present in `viewOrder(L.view)`, and Shift-clicks any row other than the last row.
   - **What goes wrong:** `o.indexOf(L.anchor)` returns `-1`, so `Math.min(a, b)` is `-1` and `o.slice(-1, a + 1)` treats `-1` as `o.length - 1`. For every row except the very last (`a < o.length - 1`), `start >= end`, so `o.slice(...)` returns `[]` and `L.sel` becomes empty — not even the clicked row is selected, and `L.anchor` is never updated so repeated Shift-clicks keep yielding an empty selection.
   - **Sure:** medium

3. **Dragging a column resize handle left triggers column sorting**
   - **File:** `app.js`
   - **Exact line:**
     `$('#grid thead').onclick = e => { const th = e.target.closest('th[data-sort]'); if (th && !e.target.closest('.colrz') && L.view && !L.view.loading && L.view.rows.length > 1) sortByColumn(th.dataset.sort); };`
   - **What the user does:** Drags a `.colrz` column resize handle inside a sortable `<th>` to the left to narrow the column and releases the mouse button while the cursor is over that `<th>` (outside `.colrz`).
   - **What goes wrong:** Because `mousedown` happened on `.colrz` and `mouseup` on its parent `<th>`, the browser dispatches `click` with `e.target` set to the `<th>`. `e.target.closest('th[data-sort]')` matches and `!e.target.closest('.colrz')` evaluates to `true`, so `sortByColumn` fires and unexpectedly re-sorts the list after resizing a column (unless the resize handler elsewhere explicitly suppresses the post-drag `click` in capture phase).
   - **Sure:** medium

## from the review of app.js-2
1. **File:** `app.js`
   - **Line:** `songMenu(e, idx.map(k => plRows()[k]).filter(Boolean), plUp() ? { from: 'lib' } : { from: 'pl', indices: idx });`
   - **What the user does:** Has a mixed playlist open in the Library window (`L.view?.mixId` is set) while the Playlist window is in Up Next mode (`plUp()` is true), then right-clicks a song in the Playlist window (`#pllist`).
   - **What goes wrong:** Passing `{ from: 'lib' }` satisfies `src.from === 'lib' && L.view?.mixId` in `songMenu`, so the Playlist window's context menu shows **"Remove from this mixed playlist"**, **"Move up"**, and **"Move down"** (when the Library view is unsorted). Clicking them mutates the unrelated mixed playlist open in the Library window (`mixById(L.view.mixId)`) instead of operating on the Playlist window.
   - **Confidence:** high

2. **File:** `app.js`
   - **Line:** `if (el.offsetHeight > area.height - 4) menuScroller(el, depth, area.height - 4);` (right after `if (n > 1) { el.classList.add('cols'); el.style.columnCount = n; }`)
   - **What the user does:** Opens a multi-column menu (`cols` enabled, e.g. a very long list of skins or playlists) with enough items that even at the maximum column count `n` (capped by `Math.floor((area.width - 8) / el.offsetWidth)`) the menu is still taller than `area.height - 4`.
   - **What goes wrong:** `menuScroller` is applied to `el` while `el` still has `.cols` and `el.style.columnCount = n`. Constraining height on a CSS multi-column element overflows excess items horizontally into extra clipped columns instead of scrolling vertically (and if `menuScroller` wraps children and adds top/bottom scroll arrows inside `el`, `column-count` distributes the wrapper/arrows across columns), leaving items unreachable or breaking the menu layout.
   - **Confidence:** medium

3. **File:** `app.js`
   - **Line:** `songMenu(e, idx.map(k => plRows()[k]).filter(Boolean), plUp() ? { from: 'lib' } : { from: 'pl', indices: idx });`
   - **What the user does:** While the Playlist window is in Up Next mode (`plUp()` is true), right-clicks a song in the Playlist window (`#pllist`) and chooses **"Play"**.
   - **What goes wrong:** Because `src.from` is `'lib'` instead of `'pl'`, `songMenu`'s Play action skips `playFromPl(...)` and calls `playList(tracks, 0)` with only the selected track(s) (typically 1 song), replacing the active playback/Up Next list with just that single track instead of jumping to it within the list.
   - **Confidence:** medium

4. **File:** `app.js`
   - **Line:** `fitPixelLetters(); addEventListener('resize', fitPixelLetters);`
   - **What the user does:** Moves the window between monitors with different DPI scaling (e.g., 1x and 2x) while the window's CSS pixel dimensions stay the same (such as in browser mode or a movable window).
   - **What goes wrong:** Changing `devicePixelRatio` without changing window dimensions does not fire `resize`, so `--pxf` remains calculated for the previous monitor's DPR—making button pixel text blurry (non-integer screen pixels) or the wrong size until the user resizes the window.
   - **Confidence:** medium

## from the review of app.js-4
1. **File:** `app.js`
   - **Line:** `if (now.join() !== was.join()) { S.plSel = new Set([...S.plSel].map(i => now.indexOf(was[i])).filter(i => i >= 0)); UPN.plShown = now; }`
   - **What the user does:** Opens the playlist window in Up Next mode (`plUp()`), clicks a song to select it, waits for playback to advance (or the queue to change/shrink), and then Shift-clicks another song to select a range.
   - **What goes wrong:** `S.plSel` is remapped to the tracks' new indices, but `S.plAnchor` is never updated (unlike in `setupReorder`). Shift-clicking anchors from the stale index—selecting the wrong range of tracks, or including out-of-bounds indices if the list shrank. (Additionally, if `UPN.items` contains the same track URI twice and the user selected the second copy, `now.indexOf(was[i])` shifts the selection to the first copy.)
   - **Confidence:** medium

2. **File:** `app.js`
   - **Line:** `} catch { out.busy = true; }   // (MusicBrainz busy or offline: shown without its details now, asked again next time)`
   - **What the user does:** Opens Artist Info for an artist whose name triggers a permanent MusicBrainz 400 error in the unescaped Lucene query `artist:"${a.name}"` (e.g., an artist name containing `"` such as `"Weird Al" Yankovic`), closes it, and opens that artist again.
   - **What goes wrong:** Every MusicBrainz failure—not just 503/network errors—sets `out.busy = true`, which skips both `ART.cache.set(a.id, out)` and `DB.set('ext:' + a.id, ...)` even when Wikipedia succeeded. Every visit to that artist repeats both the failing MusicBrainz request and the Wikipedia fetch instead of serving the cached result.
   - **Confidence:** medium

## from the review of app.js-5
1. **File:** `app.js`
   **Exact line:**
   ```js
   .map((l, i) => (/^[-*]\s/.test(l) ? '• ' + l.slice(2) : (i ? '\n' : '') + l.replace(/https?:\/\/\S+|[^\s]+|\s+/g, w => /^https?:/i.test(w) ? w : w.toUpperCase()))).join('\n');
   ```
   **What the user does:** Opens **Settings > What's new** (or receives the post-update What's new dialog) for a release whose non-bullet release notes contain a URL immediately preceded by punctuation—such as a parenthesized link `(https://discord.gg/AbCdEf)`, a Markdown autolink `<https://discord.gg/AbCdEf>`, or a quoted URL `"https://discord.gg/AbCdEf"`.
   **What goes wrong:** At the leading punctuation character (`(`, `<`, `"`), the first regex branch `https?:\/\/\S+` fails and the greedy `[^\s]+` branch consumes the entire token including the URL. Because that token does not start with `http:`/`https:`, `/^https?:/i.test(w)` returns `false` and the whole URL is uppercased (e.g. `(HTTPS://DISCORD.GG/ABCDEF)`), breaking case-sensitive links like Discord invites. In addition, because the saved notes now contain `HTTPS://`, the new cache check in `notesFor` (`if (saved && !/HTTPS?:\/\//.test(saved)) return saved;`) fails on every subsequent open, bypassing the `LS` cache and re-fetching from the GitHub API every time (failing offline and burning the unauthenticated rate limit).
   **Certainty:** high

## from the review of list-sort.js-0
1. **File:** `settings-win.js`
   **Line:** `const [, head, note] = /^(.*?)(?:\s*\((.{4,})\))?$/.exec(all) || [0, all];`
   **What the user does:** Opens Settings when any item or submenu value contains two parenthetical groups (e.g., `Sound output: Headphones (Sony WH-1000XM5) (Hands-Free)`), or when a `sub` item's current value ends in a parenthetical (e.g., Windows audio device names like `Sound output: Speakers (Realtek Audio)` or `Sound output: (default)`).
   **What goes wrong:** Because `(.*?)` is non-greedy and `(.{4,})` matches through `)` and `(`, two parentheticals are merged from the first `(` to the last `)`, rendering broken unmatched parentheses (`Sony WH-1000XM5) (Hands-Free`) in `<small>`. For `Key: Value (detail)` submenus, the parenthetical is stripped before the `:` split, moving `(detail)` out of the value column into a subtitle under the setting name—and if the entire value is parenthetical (`Sound output: (default)`), the `:` split fails, leaving a trailing `:` on `name` and an empty `value`.
   **Confidence:** high

2. **File:** `settings-win.js`
   **Line:** `box.replaceChildren(...out); box.scrollTop = top;`
   **What the user does:** Expands a submenu with more than 14 items (which gets its own `.set-sub.many` scroll container, e.g., Skins or Visualizer look), scrolls down inside it, and clicks an item—or moves the pointer out of and back into the Settings window (`pointerenter`).
   **What goes wrong:** `settingsSoon()` (at 30 ms and 700 ms) and `pointerenter` call `renderSettings()`, which only saves and restores `#set-list`'s `scrollTop`, not the `scrollTop` of `.set-sub` containers. Replacing `#set-list`'s children creates fresh `.set-sub` elements at `scrollTop = 0`, snapping the submenu back to the top.
   **Confidence:** high

3. **File:** `settings-win.js`
   **Line:** `const top = box.scrollTop, at = [...box.children].indexOf(document.activeElement);`
   **What the user does:** Tabs into an option inside an expanded submenu (`.set-sub`) and activates it with Enter or Space.
   **What goes wrong:** Submenu rows are nested inside `.set-sub` wrapper divs rather than being direct children of `#set-list`, so `[...box.children].indexOf(document.activeElement)` returns `-1`. When `settingsSoon()` re-renders `#set-list`, `box.replaceChildren(...out)` removes the focused element without restoring focus, dropping keyboard focus to `document.body`.
   **Confidence:** high

4. **File:** `settings-win.js`
   **Line:** ``nav.innerHTML = SET_GROUPS.map(([k, n]) => `<div class="mx-list${!q && k === SETW.cat ? ' sel' : ''}" data-k="${k}" tabindex="0" role="tab"><span class="n">${esc(tr(n))}</span></div>`).join('');``
   **What the user does:** Tabs to a category in the left sidebar (`#set-nav`) and presses Enter or Space to select it, or moves the pointer into the Settings window while a category tab is focused (`pointerenter` runs because `#set-list` does not contain `document.activeElement`).
   **What goes wrong:** `renderSettings()` unconditionally replaces `nav.innerHTML` without restoring focus to the active tab, destroying the focused node and dropping keyboard focus to `document.body`.
   **Confidence:** high

5. **File:** `settings-win.js`
   **Line:** `if (it.sub) { if (open) SETW.open.delete(key); else SETW.open.add(key); return renderSettings(); }`
   **What the user does:** Double-clicks (or clicks again to cancel) a submenu row whose `it.sub()` is asynchronous before `renderSettings()` finishes awaiting `it.sub()` and replacing the DOM.
   **What goes wrong:** `open` is captured at render time instead of checked live with `SETW.open.has(key)`. The second click sees the stale `open` value, repeats the same `add`/`delete` instead of toggling it back, and triggers a duplicate `renderSettings()` and `it.sub()` call.
   **Confidence:** high

6. **File:** `list-sort.js`
   **Line:** `const s = SORT_WORDS.compare(rows[a].album || '', rows[b].album || '') || track(rows[a]) - track(rows[b]); if (s) return s;`
   **What the user does:** Sorts a list by Artist or Album when an artist has tracks without an album (e.g., singles or YouTube tracks) alongside album tracks, or when an album has untagged tracks (`!r.track`) alongside numbered tracks.
   **What goes wrong:** Unlike the primary sort key (which places missing values last), `SORT_WORDS.compare('', 'Album')` returns `-1` and `track()` returns `0` vs `(disc || 1) * 10000 + track`, putting tracks with missing albums *before* named albums and tracks with missing track numbers *before* track 1.
   **Confidence:** high

7. **File:** `list-sort.js`
   **Line:** `if (order && v.next && !v.all && listSearchable(v)) { await filterView($('#q').value); if (L.view !== v) return; }`
   **What the user does:** On a partially loaded Spotify list (`v.next && !v.all`), clicks a column header to sort and, while `filterView` is still fetching remaining pages, switches back to "The list's own order" (`order = null`) and scrolls down, or clicks a different sort column.
   **What goes wrong:** `setListOrder` has no turn/generation guard around `await filterView(...)` and does not set `v.loading`. When the first `await` resolves, `L.view === v` is still true, so it still runs `renderView()` and resets `.tablewrap.scrollTop = 0`, jumping the user back to the top; and if `filterView` does not set `v.loading` or serialize pagination, a second sort click launches a concurrent `filterView` fetch on the same view.
   **Confidence:** medium

8. **File:** `list-sort.js`
   **Line:** ``if (on) th.insertAdjacentHTML('beforeend', `<i class="sort-ar">${o.desc ? '\u25BC' : '\u25B2'}</i>`);``
   **What the user does:** Clicks a sortable column header repeatedly (or switches between sortable columns) in a view where `renderView()` updates rows without rebuilding `#grid thead` from scratch.
   **What goes wrong:** Existing `.sort-ar` icons are never removed before inserting a new one (even though the preceding line clears `.sorted` and resets `aria-sort`), causing duplicate arrows (`▲▼`) to accumulate on the active column and stale arrows to remain on previously sorted columns.
   **Confidence:** medium

## from the review of main.js-0
1. **`local-tags.js`**
   - **Line:** `function readTags(filePath, wantCover = false, covers = null) {`
   - **What the user does:** Scans a local music library with multiple tracks per album folder (triggering `local-scan.js` → `readTags(fp, false, covers)`).
   - **What goes wrong:** `covers` is added to both `findFolderCover(dir, covers)` and `readTags(..., covers = null)`, and `local-scan.js` passes a `Map`, but there is no change inside `readTags` forwarding `covers` to `findFolderCover`. `covers` is therefore always `undefined` inside `findFolderCover`, so the folder-cover cache is never populated or used and every song still runs `fs.statSync` across `COVER_NAMES`.
   - **Certainty:** high

2. **`main.js`**
   - **Line:** `return added.length ? { folders: LF.folders, tracks, added, dlFolder: lfDlFolder() } : null;`
   - **What the user does:** Drags and drops a folder containing no supported audio files (e.g., an empty folder or a folder of non-audio files) into Soranix (`add-paths`).
   - **What goes wrong:** Because `addedDirs.length` is non-zero, execution continues past the early return, pushes the folder into `LF.folders`, runs `await lfScanAll(false)` (which saves `LF.folders` to config via `lfSaveCfg()`), and starts watching it via `lfWatchSync()`, then returns `null` since `added.length === 0`. The renderer treats `null` as nothing added and does not update its folder list, while the folder is silently persisted and watched in the background until a later refresh/restart.
   - **Certainty:** high

3. **`main.js`**
   - **Line:** `spw.webContents.session.webRequest.onBeforeSendHeaders({ urls: ['https://*.spotify.com/*', 'https://*.google.com/*', 'https://*.facebook.com/*', 'https://*.apple.com/*'] }, (d, cb) => {`
   - **What the user does:** Opens Spotify Web / signs into Spotify when another feature sharing the default session also relies on `webRequest.onBeforeSendHeaders`.
   - **What goes wrong:** In Electron, `session.webRequest.onBeforeSendHeaders` only holds a single listener per session—calling it replaces any previous listener rather than chaining. Even though the callback guards with `d.webContentsId !== wcId`, attaching it to the shared default session silently wipes out any existing `onBeforeSendHeaders` listener on that session (and any listener registered later on the default session will silently wipe out Spotify's header spoofing).
   - **Certainty:** medium

4. **`main.js`**
   - **Line:** `if (win && !win.isDestroyed()) win.webContents.send('lf-event', { type: 'changed', folders: LF.folders, tracks });`
   - **What the user does:** Adds or removes a local music folder while a background watcher scan (`lfWatchSync`) is already in progress.
   - **What goes wrong:** `remove-folder`, `pick-folder`, and `add-paths` mutate `LF.folders` immediately before awaiting the serialized `lfScanAll(false)` queue. When the already-running watcher scan finishes, it sends the newly mutated `LF.folders` paired with `tracks` scanned from the old folder list (and `lfScanNow` writes that mismatched `LF.folders` / `LF.cache` to disk via `lfSaveCfg()`) until the queued scan finishes and overwrites it.
   - **Certainty:** medium

5. **`main.js`**
   - **Line:** `if (!spwLoggingIn || !/^https:\/\/accounts\.google\.com\/[^?#]*(?:rejected|disallowed)/i.test(String(url || ''))) return;`
   - **What the user does:** Attempts Google sign-in inside the Spotify login window and Google rejects the embedded browser via a query parameter (such as `?error=disallowed_useragent`) instead of a `/rejected` path.
   - **What goes wrong:** `[^?#]*` stops matching at `?`, so `disallowed` in the query string never matches; the login window stays open on Google's error page instead of hiding and sending `'login-refused'` to Soranix.
   - **Certainty:** low

## from the review of main.js-1
1. **File:** `local.js`
   - **Exact lines:**
     - `if (plUp() && locOn()) plAdd(added, false); else { S.pl.push(...added); renderPL(); }` (in `lfOpenFiles`, `if (addToPlaylistOnly)` branch)
     - `if (plUp() && locOn()) plAdd(added, false); else { S.pl.push(...added); renderPL(); } showWin('pl', true);` (in `lfOpenFiles`, non-local mode branch after `if (locOn()) return playList(added, 0);`)
     - `if (plUp() && locOn()) plAdd(added, false); else { S.pl.push(...added); renderPL(); }` (in `setupLocalMusic` drop handler, `if (ontoPl || !locOn())` branch)
   - **What the user does:** Opens local audio files, uses "add to playlist", or drags and drops local audio files/folders while in a non-local mode (`!locOn()` — note that in the second `lfOpenFiles` site `locOn()` is guaranteed false, so the `else` branch always runs), or adds/drops local files onto `#w-pl` in local mode when `plUp()` is false.
   - **What goes wrong:** `savePL()` was dropped from the `else` branch in all three places. The added tracks are pushed to `S.pl` and rendered in the playlist window, but are never saved, so they disappear when the app is restarted/reloaded (or when the playlist is reloaded from storage).
   - **Confidence:** medium (depends on `savePL()` still being required for persistence and not having been moved into `renderPL()` elsewhere in the codebase).

## from the review of skin-windows.js-0
1. **Animated skin cursors never stop on `mouseout`**
   - **File:** `skin-windows.js`
   - **Line:** `const el = e.target; if (el === SKIN_CUR.el) return;` (in `skinCursorOver`)
   - **What the user does:** Enables the skin's mouse cursors with a skin containing animated (`.ani`) cursors, hovers over a skinned window or control, and then moves the mouse out of the Soranix window.
   - **What goes wrong:** When the pointer leaves the animated element, `mouseout` fires with `e.target === SKIN_CUR.el`. The early `if (el === SKIN_CUR.el) return;` short-circuits before `skinCursorStop()` and before the `e.type === 'mouseout'` check, making the `mouseout` stop path unreachable for the active element. The `setTimeout` animation loop keeps running indefinitely in the background (repeatedly setting `cursor: ... !important` on `el`), leaves the inline `!important` cursor stuck if the element's state changes (e.g., becomes `:disabled` or enters `.lyr-syncing`), and retains/mutates `el` if it is removed from the DOM until another element in the document receives `mouseover`.
   - **Confidence:** high

2. **Dialogs appended directly to `document.body` or `#desktop` are missed by the title observer**
   - **File:** `skin-windows.js`
   - **Line:** `else for (const n of x.addedNodes) if (n.querySelectorAll) for (const w of n.querySelectorAll('.win.dlg')) {` (in `skinTitles`)
   - **What the user does:** Opens a dialog while a skin is active, where the `.win.dlg` element is appended directly as a child of `document.body` or `#desktop` rather than inside an outer wrapper element.
   - **What goes wrong:** `n.querySelectorAll('.win.dlg')` only searches descendants of `n` and never matches `n` itself. Any `.win.dlg` added directly to `document.body` or `#desktop` is skipped, so its title never gets rendered in the skin's `gen.bmp` letters, its title mutations aren't observed, and its subpixel `translate` alignment isn't applied.
   - **Confidence:** medium

3. **Skins whose `gen.bmp` has no separator after `Z` fail validation before trailing columns are trimmed**
   - **File:** `skin-windows.js`
   - **Line:** `if (x === from || x - from > 14) return null;   // (no letters here, or not Winamp's)` (in `skinLetters`)
   - **What the user does:** Loads a skin whose `gen.bmp` has no separator pixel after `Z` (the exact case `skinReadLetters` later attempts to trim) and has more than 14 pixels from the start of `Z` to the right edge of the bitmap.
   - **What goes wrong:** For `i === 25` (`Z`), the scan runs to `width`. Because `x - from > 14` is enforced inside `skinLetters` before `skinReadLetters` trims the trailing plain columns off `on[25]` / `off[25]`, `skinLetters` returns `null` and discards the skin's title-bar letter sheet entirely, leaving window titles unskinned.
   - **Confidence:** medium

## from the review of skin-windows.js-1
1. **File:** Not shown in diff (diff header omitted)
   - **Exact line(s):**
     ```js
     ${W} .grid tbody tr[data-i]:hover td{background:${mix('selBg', 35, 'transparent')}}
     ```
     (vs. `${W} .grid tbody tr.sel td{background:${v('selBg')};color:${v('selText')}}`)
   - **What the user does:** With a skin active, clicks a track row in the library grid (`.grid`) to select it, or hovers the pointer over a selected row.
   - **What goes wrong:** `tr[data-i]:hover td` has higher specificity (`(0, 3, 3)` beyond `${W}`) than `tr.sel td` (`(0, 2, 3)`), so while the cursor is on a selected row (including immediately after clicking it), the 35% hover tint overrides the solid `selBg` background while `color` remains `selText`. On skins where `selText` contrasts with `selBg` but not `itemBg` (e.g., white `selText` on a light `itemBg`, or black `selText` on a dark `itemBg` with a bright `selBg`), the selected row's text becomes low-contrast or unreadable.
   - **Certainty:** High

2. **File:** Not shown in diff (diff header omitted)
   - **Exact line(s):**
     ```js
     ${W} .grid tbody tr.cur:not([class*="svc-"]) td{color:${v('curText')};font-weight:bold}
     ```
     (vs. `${W} .grid tbody tr.sel td{background:${v('selBg')};color:${v('selText')}}`)
   - **What the user does:** With a skin active, selects the currently playing non-service track row (`.cur` without a `svc-*` class) in the library grid.
   - **What goes wrong:** `tr.cur:not([class*="svc-"]) td` has higher specificity (`(0, 3, 3)` beyond `${W}`) than `tr.sel td` (`(0, 2, 3)`) and omits `:not(.sel)` (unlike the sibling `tr.cur.svc-${k}:not(.sel) td` rule). Selecting the playing row therefore combines `background: selBg` with `color: curText` instead of `selText`, making the text low-contrast or invisible on skins where `curText` and `selBg` share a similar accent color.
   - **Certainty:** High

3. **File:** Not shown in diff (diff header omitted)
   - **Exact line(s):**
     ```js
     const lyr = ':is(.lyrth-green,:not([class*="lyrth-"]))';   // (a lyrics or comments theme has colours of its own)
     ```
     and
     ```js
     ${W} :is(.tree,.tablewrap,.mx-lists,.mx-songs,.art-body,.login,.dlg-msg,.lyrs-list,.about-box,.lyru-text,#set-list,.np-art,.md-stage),${W} ${lyr} .lyr-text,${W}${lyr} .lyr-text,${C} .upn-list,${C} #vz-cv{${well}}
     ```
   - **What the user does:** With a skin active, switches the lyrics view to a custom lyrics theme (a `lyrth-*` class other than `lyrth-green` or `lyrth-skin`).
   - **What goes wrong:** Because `:not([class*="lyrth-"])` matches any element lacking a `lyrth-*` class, `${W}${lyr} .lyr-text` still matches whenever `lyrth-*` is on a descendant inside `${W}` (since `${W}` itself has no `lyrth-*` class), and `${W} ${lyr} .lyr-text` still matches whenever `lyrth-*` is on `${W}` itself and any wrapper element (e.g., window body) sits between `${W}` and `.lyr-text`. The skin's `${well}` border and `box-shadow: none` therefore leak onto `.lyr-text` for all custom lyrics themes.
   - **Certainty:** High

4. **File:** Not shown in diff (diff header omitted)
   - **Exact line(s):**
     ```js
     ${W} .lyrth-skin .lyr-text{border-radius:0;${well};background:${v('lcdBg')}} ${W} .lyrth-skin :is(.lyr-line,.lyr-plain){color:${v('lcdText')}} ${W} .lyrth-skin .lyr-msg{color:${v('lcdDim')}}
     ${W} .lyrth-skin .lyr-line.on,${W} .lyrth-skin .lyr-line.on span,${W} .lyrth-skin .lyr-line.on.words :is(.w,.w.ar){color:${v('lcdOn')}}
     ```
   - **What the user does:** With a skin active, selects the `lyrth-skin` theme on a window that places the `lyrth-*` class directly on the `${W}` window element itself (as implied by `${W}${lyr} .lyr-text` earlier in the diff).
   - **What goes wrong:** Every `.lyrth-skin` rule uses a descendant combinator (`${W} .lyrth-skin ...`) and omits `${W}.lyrth-skin ...`, so none of those rules match when `.lyrth-skin` is on `${W}`, leaving the lyrics pane without the skin's LCD background or text colors.
   - **Certainty:** Medium

5. **File:** Not shown in diff (diff header omitted)
   - **Exact line(s):**
     ```js
     ${W} :is(.tree,.tablewrap,.mx-lists,.mx-songs,.art-body,.login,#set-list,.set-sub){background-color:${v('itemBg')};color:${v('itemFg')}}
     ```
     (together with `${W} :is(.art-about,.art-facts,.login,.about-box,.dlg-msg) a{color:${v('curText')};text-decoration:underline}` and `${W} :is(.spf-pick-t,.lyrs-t){color:${v('itemFg')}} ${W} :is(.spf-pick-s,.spf-pick-d){color:${v('itemDim')}}`)
   - **What the user does:** With a skin whose `itemBg` differs in brightness from the base theme or `winBg` (for example, a light skin with dark `itemFg`/`curText`), opens the Lyrics Search list (`.lyrs-list`), the About dialog (`.about-box`), or the track picker (`.spf-pick-*`).
   - **What goes wrong:** `.lyrs-list` and `.about-box` receive the sunken `${well}` border and have their inner text/links colored for `itemBg` (`itemFg`, `itemDim`, `curText`), but neither container (nor the `.spf-pick-*` container) is given `background-color:${v('itemBg')}` (and `.about-box` is not given `color:${v('itemFg')}`). Their foreground colors are therefore drawn over the unskinned default background (or `winBg`), causing unreadable text/links when the brightnesses conflict.
   - **Certainty:** Medium

## from the review of skin.js-0
1. **file:** `skin.js`
   **line:** `let grip = 38;` / `for (let y = 14; y < 38 && grip === 38; y++) for (let x = 256; x < 276; x++) if (!near(at(x, 72 + y), at(x, 72 + 13))) { grip = y; break; }` / `const rows = [0, 1, 2, 3, 4]; for (let y = grip; y < 38; y++) rows.push(y);`
   **what the user does:** Applies a skin without `gen.bmp` (with "Frame the other windows like the playlist" on) whose `pledit.bmp` bottom-right corner has low contrast against row 13 (every pixel in `x = 256..275, y = 14..37` within 40 per RGB channel of `y = 13`, e.g. a dark-on-dark, monochrome, or flat/gripless skin).
   **what goes wrong:** `grip` remains `38` with no fallback, so `rows` is only `[0, 1, 2, 3, 4]` (`H = 5`, `--sk-gfb = 5`). In `gBL` and `gBR`, neither `y >= 34` nor `y >= grip` ever executes, so every general window's bottom frame collapses to a 5 px strip with no bottom border, feet, or resize grip. (Similarly, if only the bottom bevel at `y = 35..37` exceeds 40, the grip and part of the `34..37` feet are dropped.)
   **sure:** high

2. **file:** `skin.js`
   **line:** `if (!p || !skinGenFill() || p.width < 280 || p.height < 110) return null;`
   **what the user does:** Applies a skin without `gen.bmp` whose `pledit.bmp` is cropped to the exact playlist sprite bounds (`276×110`, since `plBR` is `126 + 150 = 276` wide) without the 4 px unused right margin of the 280 px template.
   **what goes wrong:** `skinGenPlan` and `skinGenFromPlaylist` only read columns `0..275` (`x < 276`, `256 + 20 = 276`), yet `p.width < 280` rejects widths `276..279` and returns `null`, leaving all general windows unframed even though the playlist itself frames fine and all required pixels are present.
   **sure:** medium

3. **file:** `skin.js`
   **line:** `if (SKIN.on) skinApply(LS.get('skin', '')).catch(() => {});`
   **what the user does:** Toggles Settings > "Frame the other windows like the playlist" while a skin is active, and either (a) switches to "Soranix (no skin)" or another skin before the async `skinApply` finishes reading/unzipping the `.wsz`, or (b) the active `.wsz` file was deleted/moved since startup.
   **what goes wrong:** In (a), `skinApply` has no cancellation/generation check, so the stale reapply from `setSkinGenFill` can complete after `skinOff()` (or another `skinApply`) and silently overwrite the user's choice and `LS` skin setting. In (b), `.catch(() => {})` swallows the read error while `showMsg` still reports `OTHER WINDOWS: FRAMED` / `OTHER WINDOWS: PLAIN` even though the windows were not updated.
   **sure:** low

## from the review of viz-more.js-0
1. **File:** `viz-more.js`
   - **Line:** `c.beginPath(); c.arc(cx + Math.cos(a) * r * (W > H ? 1.4 : 1), cy + Math.sin(a) * r, s, 0, TAU); c.fill();`
   - **What the user does:** Selects the **Spiral** visualizer and resizes the Visualizer window so it is wider than tall with an aspect ratio below ~1.4 (e.g., near-square or 4:3, such as 350×300).
   - **What goes wrong:** `R` is `Math.min(W, H) * 0.47` (`0.47 * H`), and multiplying `r` by an unclamped `1.4` stretches the horizontal radius to `~0.66 * H`, which exceeds `W / 2` whenever `H < W < ~1.32 * H` (more once dot radius `s` is included). The outer turns of the spiral clip off the left and right edges of the canvas, and resizing across `W === H` causes a sudden 40% horizontal jump (unlike `orbits`, which caps the horizontal scale at `W / H`).
   - **Confidence:** high

## from the review of ytm.js-0
1. **File:** `ytm.js`
   - **Line:** `if (decl.length) css.push(\`${prefix(lyr ? r.selectorText.split(',').map(x => '.lyrth-green ' + x.trim()).join(',') : r.selectorText)}{${decl.join(';')}}\`);` (with `if (/\.lyrth-(?!green\b|player\b)/.test(r.selectorText)) continue;` and `const lyr = /^\.lyr-(?:line|msg|plain|text)\b/.test(r.selectorText);`)
   - **What the user does:** Uses any non-Spotify service (e.g., YouTube Music, SoundCloud, Jellyfin, Plex, Navidrome) with the **Player** lyrics theme (`.lyrth-player`), which is intended to follow the active service's color alongside Default (`.lyrth-green`).
   - **What goes wrong:** Base green lyrics rules (`.lyr-line`, `.lyr-msg`, `.lyr-plain`, `.lyr-text`) are re-scoped only under `.lyrth-green`, not `.lyrth-player`. Any base `.lyr-line`/`.lyr-msg`/`.lyr-plain`/`.lyr-text` styling that `.lyrth-player` inherits rather than overriding with its own `.lyrth-player` rules will remain Spotify green instead of adopting the service's color.
   - **Confidence:** medium

2. **File:** `ytm.js`
   - **Line:** `if (YT.leaving) return new Promise(() => {});` (paired with `YT.leaving = true;` at the top of `async function switchService(s)`)
   - **What the user does:** Switches to another music service while any `webCall`/`ytCall` awaited later in `switchService` (before the page reloads) fails/rejects.
   - **What goes wrong:** Because `YT.leaving` is set before shutdown completes, a rejecting `webCall`/`ytCall` returns a never-settling promise instead of rejecting. If `switchService` awaits any `webCall`/`ytCall` (such as `ytCall('stop')`), it will hang forever before reloading, leaving the app stuck with players already paused/disconnected and `YT.leaving` permanently `true`.
   - **Confidence:** low

3. **File:** `ytm.js`
   - **Line:** `const lyr = /^\.lyr-(?:line|msg|plain|text)\b/.test(r.selectorText);`
   - **What the user does:** Uses a non-Spotify service with a non-default lyrics theme (or views elements styled by a multi-selector CSS rule).
   - **What goes wrong:** `lyr` is tested once against the start (`^`) of the entire `r.selectorText` rather than per comma-separated selector. Any rule where `.lyr-line`/`.lyr-msg`/`.lyr-plain`/`.lyr-text` is preceded by an ancestor selector or appears after a comma won't be scoped to `.lyrth-green` and will still override custom lyrics themes; conversely, any comma-separated rule starting with `.lyr-*` followed by a non-lyrics selector will wrongly prefix `.lyrth-green ` onto that other selector, breaking its service theming.
   - **Confidence:** low

## from the review of ytm.js-1
1. **File:** `ytm.js`
   **Line:** `const v = L.view, r = v.rows[i]; if (!r) return;` (together with the changed line `const tracks = viewRows(v).filter(x => x.type === 'track');` and `playList(tracks, tracks.indexOf(r));`)
   **What the user does:** Filters or sorts a Discover/card view so `viewRows(v)` differs in order or membership from `v.rows`, then clicks a cover card.
   **What goes wrong:** `tracks` was updated to use `viewRows(v)`, but `r` is still indexed from raw `v.rows[i]`. If the card click passes the displayed index into `viewRows(v)`, `v.rows[i]` selects the wrong item (opening the wrong album/artist/playlist or playing the wrong track), and if `v.rows[i]` happens to be a track filtered out of `viewRows(v)`, `tracks.indexOf(r)` returns `-1`, passing `-1` as the start index to `playList(tracks, -1)`. (This only avoids breaking if the caller passes original `v.rows` indices and `viewRows(v)` returns the same row object references.)
   **Confidence:** medium

