# Bug hunt 1: the desktop side of Soranix

Reviewed: what changed from b9de323 to bbc130e in main.js, preload.js, spw-preload.js, local-scan.js, local-tags.js, spf.js, ytm.js and build.js, and the whole local server.

**Nine bugs found and fixed, one commit each.** Every code fix has a test that failed before it and passes now. For the translations, the check itself was the failing test. All 272 tests pass (262 before), and so do `npm run -s i18n:check` and `node --check` on every root .js. The app itself was not started.

## Please check these choices

- **Three fixes are for bugs older than b9de323**: 6, 7 and 9. The task names the local server and undefined names, so I fixed them. To drop one, use `git revert` with its commit.
- **A song that another program has open stays in your list with its old details.** Before, it disappeared from the list. If you would rather hide it, only the id needs keeping.

## Fixed

| # | What you would notice | Fix | Commit |
|---|---|---|---|
| 1 | The translation check failed (since bbc130e), and the "Desktop tests" workflow runs it | `OF` and `READING YOUR MUSIC:` added in ms, pt-br, ru and sv | c9f2afd |
| 2 | A song that was locked while your folders were read got a new id, so playlists and queues lost it | It stays as it was, and is tried again next time. A file that is gone is still dropped | eeaa88a |
| 3 | A folder removed during a reading came back in that reading's answer, and its songs could still be played | Only songs of the folders and files you have when the reading ends are kept | a01c491 |
| 4 | A folder added or removed was forgotten if you closed Soranix before the reading ended | Saved before the reading | 33777da |
| 5 | A song put in a new folder during its first reading did not show up | The folder is watched before the reading | 777c026 |
| 6 | **Security:** a website that points its own name to your PC (DNS rebinding) could read your local songs and covers | Only `127.0.0.1:8888` and `localhost:8888` are answered; anything else gets 403 | 3df2d44 |
| 7 | A song or cover that can't be opened gave an uncaught error in the main process, and a file stayed open each time the player dropped a request (a jump in a song) | Both are handled by one `pipeline` helper | e34f5d9 |
| 8 | After a refused or cancelled Spotify sign-in, the hidden Spotify window stayed in memory (about 165 MB, by the note in main.js) | Its one-minute closing timer starts again | 40ed76f |
| 9 | When soundcloud.com answered 400, the error was "text is not defined" | The reason SoundCloud gives is shown | 41ff918 |

What the tests said before each fix:

- 2: the locked song was missing from the answer
- 3: the answer still had folder B, which had been removed
- 4: nothing had been saved after 1.5 s
- 5: "the folder is read again" did not happen within 4 s
- 6: 200 instead of 403 for `evil.example`
- 7: three uncaught `ENOENT`; the files were not closed after 1.5 s
- 8: the window was not closed
- 9: `ReferenceError: text is not defined`

The tests are in test/desktop-bugs.test.js, and in test/local-scan.test.js for bug 2.

## Looked at, no bug found

- **Two readings at once**: not possible, each waits for the one before.
- **Reading without end** (the watcher setting off its own reading): 300 new files gave one reading in 12 s.
- **Undefined names**: a parser went over the eight files and the page's other scripts. Only bug 9 was real.
- **Files outside the app**: I found no address that makes the server give one.
- **spw-preload.js**: the browser names it reports are the same as in main.js's headers.
- **ytm.js**: `RDCLAK` playlist links open as playlists, and other `RD` lists still don't. The new `hold` and `YT.leaving` code looks right, from reading it.
- **build.js**: every new file is packed.

## Seen, not fixed

- **A reading that fails twice never answers**, and all later ones wait for it. Only broken input does this, and the app never sends any.
- **A folder that is away during a reading** (a USB disk, a network drive) loses its songs' ids, as before b9de323. It could be handled like bug 2, but it is a choice about how the app should work.
- **`eqPush` does not exist.** spf.js and local.js call it only if it does, so those two lines do nothing. The equalizer is sent from app.js.
- **Another website can still try to play `http://127.0.0.1:8888/lf/1` in its page.** It can't read the bytes, but it may learn that a song with that number exists.

## Could not check

These need the running app, a sign-in, a build or another system:

- Google's sign-in and its refusal page
- the end of a song in YouTube Music (`hold`)
- the packed Windows build
- the attack of bug 6 in a real browser (it was tested with plain requests)
- the fixes on macOS and Linux

To try by hand: add a big music folder, remove it while "READING YOUR MUSIC" shows, close Soranix right away and open it again. The folder should stay removed.
