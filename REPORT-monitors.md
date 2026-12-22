# Report: two monitors with different resolution or scaling (issue #38)

**Not tried on real monitors.** Soranix was not started, and there are no two monitors here. The fix is checked against simulated monitors only. Please do the check at the end before you close the issue.

## Guesses

- Issue #38 has no item in NEXT-UPDATE.md, and the issue itself was not read in full. I worked from the symptom in the task. That the reporter has two different *scales* (100% next to 150%, say) is a guess: with the same scale on both, the old maths gave right numbers in the tests, whatever the size.
- The simulated monitors follow how Chromium is understood to work on Windows: a window has one scale, that of the monitor it covers most, and Windows resizes it when that changes.

## The cause

All Soranix windows live in one see-through layer over every monitor. That layer has one scale, but Windows gives each monitor's place in that monitor's own scale. main.js (`span`) mixed those numbers as if they were the same. With different scales:

1. The page had the second monitor in the wrong place or size. A window dropped on it could count as off screen, and `pullBack` / `keepVisible` in app.js moved it. In the simulation this happened in 3 of the 8 mixed-scale setups.
2. The layer had the wrong size, so it could miss part of a monitor. Nothing shows or can be clicked there.
3. The mouse check (`cursorOverShape`) and the taskbar / Alt-Tab window (`player-rect`) used the same mixed numbers.

## Fixed

- **display-layout.js** (new): the position maths, used by main.js, app.js and the tests.
- **main.js, Windows only:** the monitors and the layer are worked out in real screen pixels, then turned into page pixels with the place and scale the layer really has. If a move changes the layer's scale, it is put right once more, once. If Windows changes it later, the page is told. The mouse check, the taskbar window and its picture use the same numbers. macOS and Linux keep their old numbers (tested).
- **app.js:** a window dropped off every screen comes back to whole pixels inside the monitor, so it isn't then sent to the main one. Dragging up can reach a monitor above the page's corner. Both are small safety fixes: with the layer in its right place they should not come up.

No new text for the user, so no translations.

## Checked

- `test/display-layout.test.js` (29 tests): 10 setups with 100% to 200%, different sizes, monitors left, above and lower down, and three monitors. With the old maths all 8 mixed-scale setups failed and both same-scale ones passed. All pass now. One test runs main.js's own lines on the simulated monitors.
- All tests: 291 pass, 0 fail (262 before).
- `node --check` on every root .js: fine.
- **`npm run -s i18n:check` fails, and did before this branch too:** "OF" and "READING YOUR MUSIC:" are missing in ms, pt-br, ru and sv. They came before this work, so I left them.

## Not checked

- Real Windows with two monitors, and anything in the running app.
- Changing the scale or plugging in a monitor while Soranix runs. If Windows shrinks the layer again after the one correction, part of a monitor may stay uncovered until Soranix restarts. The page still gets the right monitor places then.
- The Alt-Tab picture on a monitor with another scale.
- On mixed scales, saved window places can shift once after the update, because the page's pixels now mean something else.

## Please try

With one monitor at 100% and the other at 125% or 150%, and again with the second one left of the main one:

1. Drag the player, alone and with docked windows, to the second monitor and let go near each corner. It should stay, and show whole.
2. Click buttons and open a menu there.
3. Minimize and restore from the taskbar, and look at the Alt-Tab picture.
4. Change one monitor's scale while Soranix is open, then repeat step 1.
