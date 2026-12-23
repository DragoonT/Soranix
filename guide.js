/* ------------------------------------------------------------------ the Guide window
   How to use Soranix: every feature, by topic, with a box that finds one by its words, and a
   Show me button that opens it. Main menu > Guide, or F1.
   The same text is docs/GUIDE.md: run `node scripts/make-guide.js` after changing it (a test checks).
   An entry: { q: what it's about, a: how, k: more words to find it by, go: what Show me opens (GUIDE_GO),
   tip: 1 when it's also under "Did you know?" }. In a: **a button or menu**, `a key`, and lines that
   start with "- " or "1. " are lists. */
const GUIDE = [
  ['start', 'First steps', [
    { q: 'Pick where your music comes from', a: 'Soranix asks when it starts: Spotify, YouTube Music, SoundCloud, your own files, radio and more. To switch later, click the **logo** in the bottom right corner of the player.', k: 'service change switch account', go: 'service' },
    { q: 'Play your first song', a: '1. Press `L` to open the library.\n2. Type a song or artist in the search box and press `Enter`.\n3. Double-click a song.', k: 'search start begin', go: 'library' },
    { q: 'The windows', a: '- **Player**: the buttons, volume and time.\n- **Library**: search, your playlists and albums.\n- **Playlist**: your own list of songs.\n- **Up Next** and **Queue**: what plays next.\n- **Now Playing**: cover, lyrics and song info.\n- **Equalizer**, **Visualizer** and **MilkDrop**: sound and visuals.\n\nOpen any of them from the main menu (the button on the left of the player\'s title bar).', k: 'open window menu', go: 'menu' },
    { q: 'Right-click things', a: 'Songs, playlists, artists, the song title on the player, the logo and the visualizers all have their own menu. If you wonder how to do something, right-click it first.', k: 'context menu options', tip: 1 },
    { q: 'Open this guide', a: 'Press `F1`, or main menu > **Guide**. Type a word in the box to find a feature, for example "skin", "lyrics" or "download".', k: 'help manual how' },
  ]],
  ['skins', 'Skins and looks', [
    { q: 'Add a skin: drag it onto Soranix', a: 'Drag a Winamp skin file, classic (`.wsz`) or modern (`.wal`), a Windows Media Player skin (`.wmz`), or the `.zip` it came in, from a folder and drop it on any Soranix window. It\'s added to your skins and put on right away.', k: 'wsz wal wmz winamp theme drop install how do i add skins', tip: 1, go: 'skinbrowser' },
    { q: 'Other ways to add a skin', a: 'In the **Skin browser** (main menu, or `Alt+S`):\n- **Load a skin file (.wsz, .wal, .wmz)...** picks one from your computer.\n- **Open the skins folder** lets you copy in many at once.\n- Or drop several files, or one ZIP full of skins, on Soranix: it adds them all.', k: 'wsz winamp theme install load folder', go: 'skinbrowser' },
    { q: 'Look at your skins before you put one on', a: 'Main menu > **Skin browser**, or `Alt+S`. Click a name, or go through them with the arrow keys or the mouse wheel over the picture, and see the skin on the left. Classic skins (`.wsz`) come first, modern ones (`.wal`) below them, then Windows Media Player ones (`.wmz`). **Apply**, `Enter` or a double-click puts it on.', k: 'preview picture try scroll choose apply', tip: 1, go: 'skinbrowser' },
    { q: 'Where to find skins', a: '**Get skins (Winamp Skin Museum)...** in the **Skin browser** (`Alt+S`) opens a website with thousands of free classic Winamp skins. Download one, then drop it on Soranix.', k: 'download wsz winamp museum website free', tip: 1, go: 'skinbrowser' },
    { q: 'Change skin, or go back to Soranix\'s own look', a: 'Main menu > **Skin browser** has the ones that come with Soranix and the ones you added: pick one and press **Apply**. **Soranix (no skin)**, at the top, is the original look.', k: 'default remove switch classic bento', go: 'skinbrowser' },
    { q: 'Remove a skin', a: 'Pick it in the **Skin browser** (`Alt+S`) and press **Remove**. Skins that come with Soranix stay.', k: 'delete uninstall', go: 'skinbrowser' },
    { q: 'Change the text font', a: 'Main menu > **Text font**, or Settings > Look and windows > **Text font**, changes the font of the player\'s text (buttons stay as they are). **Classic** goes back.', k: 'font typeface lettering 8-bit text', tip: 1, go: 'set:look' },
    { q: 'What a skin can change by itself', a: 'Everything a classic skin has pictures for: titles light up in the window you use and dim in the others, buttons show their pressed picture, and a double-click on a title bar rolls the window up into the skin\'s small bar (the equalizer\'s has volume and balance). In the playlist, **ADD**, **REM**, **SEL**, **MISC** and **LIST** open the skin\'s own pop-up buttons. `Alt` + click on the player\'s title shows the skin\'s second title bar, if it has one.', k: 'focus glow title active animated button pressed shade roll up region shape easter egg winamp', go: 'skinbrowser' },
    { q: 'Modern skins (.wal)', a: 'Skins made for Winamp 3 and 5 work too: their own shape, buttons, small bar and moving parts, and the other windows follow their look. Right-click the player for the main menu; **Music service** is there, because these skins have no logo to click. Some also have:\n- a **thinger**: a small window with a picture for each of Soranix\'s windows.\n- colour themes: main menu > **Colours of this skin**.\n\nA skin\'s crossfade button does nothing: Soranix has no crossfade.', k: 'wal winamp 3 5 modern freeform shape script thinger colour theme', go: 'skinbrowser' },
    { q: 'Windows Media Player skins (.wmz)', a: 'Skins made for Windows Media Player 7 to 11 work too: their shape, buttons, sliders, opening lids and drawers, moving pictures and extra windows. They play what Soranix plays: the song\'s name and time, volume, equalizer, and playlist. Right-click the player for the main menu. The "full mode" button opens the Library.\n\n- **Visual**: where Media Player showed its visualization, the skin plays the look you picked for Soranix\'s **Visualizer**, in the skin\'s own shape. Click it for the next look, right-click for all of them.\n- **Playlist**: the skin\'s own playlist has the songs of Soranix\'s playlist window (or Up Next, when you picked that). Double-click plays, right-click has the song\'s menu.\n- **Moving**: a Media Player skin moves on its own. Windows next to it stay where they are.\n\nWhat they can\'t do here: open websites, play their own sounds, or change video settings.', k: 'wmz wms windows media player wmp skin halo xbox theme', go: 'skinbrowser' },
    { q: 'Use the skin\'s own mouse cursors', a: 'Settings > Look and windows > **The skin\'s mouse cursors**. It\'s off at first, and only some skins have cursors.', k: 'pointer mouse cur ani animated', tip: 1, go: 'set:look' },
    { q: 'Show Soranix\'s logo on a skin', a: 'Settings > Look and windows > **Soranix\'s logo on skins**. When it\'s off you see the skin\'s own logo. Clicking there switches the service either way.', k: 'badge icon', go: 'set:look' },
    { q: 'Frame every window like the playlist', a: 'Some skins have no frame for the extra windows. Settings > Look and windows > **Frame the other windows like the playlist** gives them the playlist\'s frame.', k: 'border gen', go: 'set:look' },
    { q: 'Make everything bigger or smaller', a: 'Drag the bottom right corner of the player to any size, or pick one in main menu > **Size**. `Ctrl+D` switches double size on and off.', k: 'zoom scale resize large small double', tip: 1, go: 'size' },
    { q: 'Song covers in the lists', a: 'Settings > Look and windows > **Song covers in the library lists** shows a small cover next to each song.', k: 'art artwork image thumbnail', go: 'set:look' },
  ]],
  ['player', 'The player', [
    { q: 'The buttons', a: 'Previous, play, pause, stop, next, and **eject**, which opens the library. **SHUFFLE** and **REPEAT** are next to them. Click the position bar to jump to another part of the song.', k: 'controls transport seek eject' },
    { q: 'Volume and balance', a: 'Drag the sliders, or turn the mouse wheel over the player for the volume and over the balance slider for left and right. `Ctrl+Shift+Down` mutes.', k: 'sound loud quiet mute wheel left right pan', tip: 1 },
    { q: 'Time played or time left', a: 'Click the time, or press `Ctrl+T`.', k: 'elapsed remaining clock' },
    { q: 'The letters O A I D V', a: 'On the left edge of the player:\n- **O**: options menu.\n- **A**: always on top of other windows.\n- **I**: song info.\n- **D**: double size.\n- **V**: visualizer menu.', k: 'clutter bar options', tip: 1 },
    { q: 'Mini mode', a: 'Press the **minimize** button on the player, or `Ctrl+M`, for a small bar with the song and the buttons. Press it again, or double-click the song name on the bar, to go back. The button works like this in skins too.', k: 'small compact tiny bar minimize minimise', go: 'mini' },
    { q: 'Dock windows together', a: 'Drag a window next to another one and it snaps on. Dragging the player\'s title bar then moves everything docked to it.', k: 'snap attach move stick' },
    { q: 'Roll a window up', a: 'Double-click its title bar to shrink it to just that bar, and again to open it.', k: 'shade collapse minimize', tip: 1 },
    { q: 'Keep Soranix on top', a: 'Click **A** on the player\'s left edge, or Settings > Look and windows > **Always on top**.', k: 'pin above front', go: 'set:look' },
    { q: 'A window is lost or in the wrong place', a: 'Settings > Advanced and reset > **Reset windows to default** puts them all back.', k: 'missing off screen reset position monitor', go: 'set:more' },
  ]],
  ['find', 'Library and search', [
    { q: 'Search for music', a: 'Press `Ctrl+K`, type, and press `Enter`. The tabs under the box choose songs, albums, artists or playlists.', k: 'find look up', go: 'library' },
    { q: 'Search inside a playlist', a: 'Open the playlist and press `Ctrl+F`. Only the songs that fit stay in the list.', k: 'filter find liked songs' },
    { q: 'Search for exactly what you want', a: 'Type `artist:"Nas"`, `album:"Illmatic"`, `track:"One Love"` or `year:1990-1999`, alone or together. The **?** next to the search box lists them.\n\nSoundCloud knows artist and track only. Radio, TuneIn and Pandora are searched by plain words.', k: 'commands filter genre year exact advanced', tip: 1 },
    { q: 'Sort a list', a: 'Click a column\'s name, or the **Sort** button under the list: title, artist, album, time, year and more. Click again to turn it around, and once more for the original order. Your playlist on the service doesn\'t change.', k: 'order arrange alphabetical date added' },
    { q: 'Play something you copied: links', a: 'Copy a Spotify, YouTube Music or SoundCloud link and press `Ctrl+V` in Soranix, or drag the link onto it.\n\nSettings > General > **Links** can also ask to play every music link you copy.', k: 'paste url drag share discord browser', tip: 1, go: 'set:general' },
    { q: 'Discover new music', a: 'Open **Discover** in the library for a page of picks from your service. With Spotify, **New mix** makes a new one.', k: 'recommend mix suggestions', go: 'library' },
    { q: 'Similar music after a searched song', a: 'When you play a song from search, similar music follows it. To play the other results instead, turn off Settings > Sound and playback > **After a searched song, play similar music**.', k: 'radio autoplay related', go: 'set:sound' },
    { q: 'See an artist or an album', a: 'Click an artist\'s name, or right-click a song > **Go to artist** or **Go to album**. The artist window has a biography and links.', k: 'biography discography wikipedia' },
    { q: 'Favorites from every service', a: 'Right-click a playlist, album, artist or station > **Add to Favorites**. They\'re together under **Favorites** in the library, whichever service they\'re from. Settings > Music services > **Favorites** can save them to a file.', k: 'star bookmark backup export', go: 'library' },
    { q: 'Go back', a: '`Alt+Left` and `Alt+Right` go back and forward in the library.', k: 'history previous page' },
  ]],
  ['lists', 'Playlists and queue', [
    { q: 'Mix songs from every service in one playlist', a: 'Right-click any song > **Add to My playlists**, or drag songs onto a list in the My playlists window. Spotify, YouTube Music, SoundCloud, radio and your own files can sit side by side: Soranix switches service by itself.\n\nOpen the window with **MY LISTS** on the playlist window, or its **LIST OPTS** button > **My playlists...** with a skin.', k: 'mixed combine own playlist custom', tip: 1, go: 'mylists' },
    { q: 'The playlist window', a: 'It holds your own list of songs. Drag songs in from the library, drag them up or down to reorder, press `Del` to remove. Select several with `Ctrl` or `Shift`, or all with `Ctrl+A`.', k: 'editor reorder remove PL', go: 'playlist' },
    { q: 'Sort, shuffle or clean up the playlist', a: 'The **MISC** button sorts by title, artist, album, time or service, mixes the order, turns it around, and removes duplicates.', k: 'randomize duplicate order clear', go: 'playlist' },
    { q: 'Show what plays next in the playlist window', a: 'Right-click the **PL** button on the player and choose **Up Next**, or **Your own list** to go back.', k: 'PL UP mode', tip: 1, go: 'playlist' },
    { q: 'Play a song next: the queue', a: 'Right-click a song > **Add to queue**. The **Queue** window (main menu) shows the songs you added, and **Up Next** everything that follows. Double-click a song there to jump to it.', k: 'later line up next', go: 'queue' },
    { q: 'Make or change a playlist on your service', a: 'Press `Ctrl+N` for a new one. Right-click a song > **Add to playlist**. In playlists you own, drag songs to reorder them; right-click a playlist to rename or delete it. What\'s possible depends on the service.', k: 'create edit rename delete spotify' },
    { q: 'Bring in a playlist from another app', a: 'In the My playlists window press **Import...** and open a CSV file from TuneMyMusic, Exportify or Soundiiz. Each song is looked up on YouTube Music. Click a song to pick another match, then save it as a list or download it.', k: 'csv transfer import move', tip: 1, go: 'mylists' },
  ]],
  ['now', 'Lyrics and song info', [
    { q: 'See the lyrics', a: 'Main menu > **Now Playing window**. Lyrics follow the song when timed ones exist. Click a line to jump there.', k: 'karaoke text words synced', go: 'now' },
    { q: 'Wrong or missing lyrics', a: 'Press **Search** in the lyrics, type the song and artist, and pick the right ones. Soranix remembers your pick.', k: 'fix change find', go: 'now' },
    { q: 'Lyrics too early or too late', a: 'Use the two arrows under the lyrics, or turn the mouse wheel over the number between them.', k: 'sync timing offset delay' },
    { q: 'Tap to sync', a: 'In the lyrics press **Search** and turn on **Smart lyrics**. Then press **Sync** and click the line being sung right now. Click a second line later on to match the speed too.', k: 'smart timing sync' },
    { q: 'Share lyrics nobody has yet', a: 'If a song has none, you can paste them or open an `.lrc` or `.txt` file and upload them to LRCLIB for everyone.', k: 'upload lrc add' },
    { q: 'Change the lyrics colours', a: 'Press **Theme** under the lyrics. There are more than 30, and with a skin on there\'s one that matches it.', k: 'theme colour color style', tip: 1, go: 'set:lyrics' },
    { q: 'Song info', a: 'Click **I** on the player\'s left edge, or **Info** in Now Playing: release date, album, a link to the song and more.', k: 'details release album' },
    { q: 'Watch the music video', a: 'With YouTube Music, press **Video** in Now Playing to see the video in place of the cover.', k: 'youtube clip', tip: 1, go: 'now' },
    { q: 'Read and write comments', a: 'With YouTube Music or SoundCloud: main menu > **Song comments**. They scroll by like a chat, and SoundCloud\'s appear at their moment in the song. Signed in, you can post your own.', k: 'irc chat reply like', go: 'chat' },
  ]],
  ['visuals', 'Visualizers and MilkDrop', [
    { q: 'The Visualizer window', a: 'Main menu > **Visualizer window**. It has 42 looks. Click the picture for the next one, or right-click to pick from the list.', k: 'spectrum bars fire looks', go: 'viz' },
    { q: 'A new look with every song', a: 'Right-click the visualizer > **New look with every song**.', k: 'auto random change', tip: 1, go: 'viz' },
    { q: 'Visualizer in the skin\'s colours', a: 'With a skin on, right-click the visualizer > **The skin\'s colours**. Turn it off for the original colours.', k: 'colour color tint', go: 'viz' },
    { q: 'The small one on the player', a: 'Click it to switch between bars, a line and off.', k: 'spectrum oscilloscope analyzer' },
    { q: 'Open MilkDrop', a: 'Double-click the small visualizer on the player. Double-click MilkDrop\'s picture for full screen, and press `Esc` to leave. With two screens it can fill both.', k: 'fullscreen butterchurn visuals dual', tip: 1, go: 'milkdrop' },
    { q: 'Get more MilkDrop presets', a: 'Right-click MilkDrop > **MilkDrop presets** > **Get more presets...**. You can also drop classic Winamp `.milk` files or Butterchurn `.json` presets on Soranix. A few `.milk` files stay black, because they need pictures of their own.', k: 'download add milk json', go: 'milkdrop' },
    { q: 'Keep the presets you like', a: 'Press the star, or `F`, while one plays. The arrow next to it lists your favorites, and **Only my favorites** plays just those.', k: 'favorite favourite star' },
    { q: 'Lyrics and comments on MilkDrop', a: 'Settings > Lyrics and visualizers has a switch for each. Comments need YouTube Music or SoundCloud.', k: 'overlay text karaoke', go: 'set:lyrics' },
  ]],
  ['sound', 'Sound', [
    { q: 'Use the equalizer', a: 'Press `Alt+G`. Switch it on with **ON**, then drag the bands. Double-click a band to set it back to the middle.', k: 'eq bass treble', go: 'eq' },
    { q: 'Equalizer presets', a: 'Press **PRESETS** for Rock, Dance, Full Bass and others. **Save as preset...** keeps your own settings.', k: 'eq bass classical club save', go: 'eq' },
    { q: 'A different equalizer for each song', a: 'Switch on **AUTO** in the equalizer. What you set while a song plays comes back when that song plays again.', k: 'eq remember auto', tip: 1, go: 'eq' },
    { q: 'Choose your speakers or headphones', a: 'Settings > Sound and playback > **Sound output**. Only Soranix moves; other programs stay where they are.', k: 'device output bluetooth headset', go: 'set:sound' },
    { q: 'Stop by itself: sleep timer', a: 'Right-click the song on the player > **Sleep timer**: 5 to 90 minutes, or at the end of the song.', k: 'night bed off', tip: 1 },
    { q: 'Go on where you stopped', a: 'Settings > Sound and playback > **Resume where you left off**. After a restart, Play picks up the last song at the same second.', k: 'continue remember restart', go: 'set:sound' },
    { q: 'Quieter while friends talk', a: 'Settings > Sound and playback > **Lower music while someone talks** works with Discord, TeamSpeak and others. Choose how much.', k: 'duck voice chat call game', tip: 1, go: 'set:sound' },
    { q: 'Your own startup sound', a: 'Settings > Sound and playback > **Startup sound** > **Pick a sound file...** plays it each time Soranix starts.', k: 'intro llama winamp', go: 'set:sound' },
  ]],
  ['services', 'Music services', [
    { q: 'Choose which services you see', a: 'Right-click the **logo** on the player and tick the ones you use.', k: 'hide show remove', tip: 1, go: 'set:service' },
    { q: 'Spotify without Premium', a: 'Choose **Spotify Free** in the library and sign in on Spotify\'s own page. Your playlists and Liked Songs come from Spotify, and the sound from YouTube Music. If a song is the wrong one, song info > **Wrong song? Pick another** fixes it for good.', k: 'free account login', go: 'set:service' },
    { q: 'Spotify Premium', a: 'It needs a free Client ID that you make once:\n1. On developer.spotify.com/dashboard, press **Create app**.\n2. As Redirect URI, add `http://127.0.0.1:8888/`.\n3. Under **User Management**, add your own Spotify account.\n4. Copy the **Client ID**, paste it in Soranix\'s library window, and press **Connect**.', k: 'client id login developer setup', go: 'set:service' },
    { q: 'YouTube Music', a: 'It works without an account. Sign in from the library to get your Liked music and playlists, and to give songs a **thumbs up** or **thumbs down**: right-click a song, or use the two thumbs in Now Playing. When your own songs are done, YouTube Music goes on with songs it picks: **Up Next** shows the ones coming up and the ones it played.', k: 'google login yt like dislike thumbs' },
    { q: 'SoundCloud', a: 'It works without an account. For your likes and playlists, press **Sign in to SoundCloud** in the library: SoundCloud\'s page opens in your browser, and your browser then opens Soranix again. Songs marked "(Go+)" need SoundCloud\'s own subscription and are skipped. SoundCloud songs can\'t be downloaded.', k: 'login likes browser download' },
    { q: 'Your own music files', a: 'Pick **Local player**, then drop files or folders on Soranix, or use main menu > **Add folder...**. MP3, FLAC, M4A, OGG, Opus and WAV work, with their covers and lyrics. New files in your folders show up by themselves. To take out a song you added by itself, right-click it > **Remove from My music**; the file stays on your PC.', k: 'mp3 flac local folder drag drop pc computer', tip: 1 },
    { q: 'Radio', a: 'Pick **Radio** for thousands of live stations, by name, genre or country. If you have a station\'s own address, use the **By URL** tab. **TuneIn** has more stations, and podcasts.', k: 'station stream live url podcast tunein' },
    { q: 'Your own server: Plex, Jellyfin, Navidrome', a: 'Pick yours and sign in from the library. Navidrome also covers other Subsonic servers. Soranix keeps an encrypted login token, never your password.', k: 'subsonic self hosted nas' },
    { q: 'Pandora', a: 'Only in the USA. Your stations are listed as playlists. Right-click a song for **Thumbs up**, **Thumbs down** and **I\'m tired of this song**.', k: 'station thumbs' },
    { q: 'Skip the question at the start', a: 'Settings > Music services > **Music service** > untick **Ask every time Soranix starts**.', k: 'choose your music startup ask', go: 'set:service' },
    { q: 'Show your music on Discord', a: 'Works with Spotify Premium, YouTube Music and SoundCloud. Settings > Music services > **Discord activity...** explains the setup, done once. Then the Discord button in the library turns it on and off.', k: 'rich presence status listening', go: 'set:service' },
    { q: 'Scrobble to Last.fm', a: 'Settings > Music services > **Last.fm** > **Connect to Last.fm...**. Songs from every service are counted.', k: 'history scrobbling', go: 'set:service' },
  ]],
  ['download', 'Downloads', [
    { q: 'Download songs', a: 'Right-click a song, several songs or a playlist > **Download...**. Untick what you don\'t want, choose M4A or MP3, and press **Download**. Title, artist, album and cover are filled in.', k: 'save mp3 m4a offline', tip: 1 },
    { q: 'The first download', a: 'Soranix first fetches two free tools, yt-dlp and ffmpeg, so it takes a little longer. This happens once.', k: 'ytdlp ffmpeg slow' },
    { q: 'Download from a YouTube link', a: 'Main menu > **Download a YouTube link...**, paste a YouTube or YouTube Music link (a song, video, album or playlist) and press **Download link**.', k: 'url paste video album playlist youtube music' },
    { q: 'Play your downloads', a: 'In the Local player, press **+ Add Soranix downloads**.', k: 'local offline files folder' },
  ]],
  ['computer', 'Soranix and your computer', [
    { q: 'Keep playing when you close it', a: 'With Settings > General > **Close to tray**, X hides Soranix and the music goes on. Right-click its icon near the clock to quit.', k: 'background tray exit quit', tip: 1, go: 'set:general' },
    { q: 'Control it from games and other apps', a: 'Your keyboard\'s media keys work. Settings > General > **Global hotkeys** adds `Ctrl+Alt+Space` for play and pause, and `Ctrl+Alt` with the arrows for songs and volume.', k: 'shortcut media keys fullscreen', tip: 1, go: 'set:general' },
    { q: 'See the song when it changes', a: 'Settings > General has **Song popup**, a small note in the corner of the screen, and **Song on the taskbar button**, with its name and progress.', k: 'notification toast taskbar', go: 'set:general' },
    { q: 'Start with your computer', a: 'Settings > General > **Open Soranix when** your system starts.', k: 'autostart boot login windows', go: 'set:general' },
    { q: 'Change the language', a: 'Settings > General > **Language**.', k: 'english swedish russian portuguese malay translate', go: 'set:general' },
    { q: 'Updates', a: 'Soranix looks for new versions and asks before it installs one. Settings > General > **Check for updates** looks right away, and **What\'s new in this version** lists the changes.', k: 'version new upgrade', go: 'set:general' },
    { q: 'Control Soranix from scripts and AI agents', a: 'Settings > Advanced and reset > **Local API**. It\'s off until you turn it on. Keep its token private: anyone who has it can control the player.', k: 'api mcp home assistant automation token', go: 'set:more' },
    { q: 'Take it on a USB stick', a: 'Put an empty file called `portable.txt` next to Soranix. Settings, logins and downloads then stay in a `data` folder beside it.', k: 'portable usb zip', tip: 1 },
  ]],
  ['help', 'When something is wrong', [
    { q: 'Find any setting', a: 'Press `Ctrl+P` and type a word in **Find a setting**.', k: 'preferences options', go: 'set:' },
    { q: 'The windows flash white', a: 'Settings > Advanced and reset > **Hardware acceleration** > **Always off**, then restart.', k: 'flicker graphics gpu blank', go: 'set:more' },
    { q: 'Spotify asks you to wait', a: 'Spotify limits how often an app may ask it for lists. Saved playlists keep opening, and Soranix goes on by itself when the wait is over.', k: 'cooldown rate limit 429 blocked' },
    { q: 'Spotify says you\'re not registered (403)', a: 'On developer.spotify.com/dashboard, open your app\'s **User Management** and add the Spotify account you sign in with.', k: 'error login premium client id' },
    { q: 'No sound', a: 'Look at the volume and mute first, then at Settings > Sound and playback > **Sound output**: it may be set to speakers that aren\'t connected.', k: 'silent quiet audio broken', go: 'set:sound' },
    { q: 'A list looks old or wrong', a: 'Settings > Advanced and reset > **Clear saved playlists and songs (cache)** makes Soranix load them again. Your playlists themselves aren\'t touched.', k: 'refresh reload cache', go: 'set:more' },
    { q: 'Ask for help', a: 'Main menu > **About Soranix** has your version and every keyboard shortcut. You can ask questions on Soranix\'s Discord: https://discord.gg/NGJ5wzVEd5', k: 'support bug report contact community', go: 'about' },
  ]],
];
const GUIDE_TIPS = ['tips', 'Did you know?', GUIDE.flatMap(([, , es]) => es.filter(e => e.tip))];

/* the entries that have every word typed (none has: those with the most of them, at least half),
   words in their name counting more */
const guidePlain = s => String(s).toLowerCase().normalize('NFD').replace(/[\u0300-\u036f]/g, '').replace(/[`*"]/g, '');
const GUIDE_SMALL = new Set('oh didn didnt t know app soranix please want a an and are can do does for how i in is it my of on or the there this to what where which with'.split(' '));
function guideFind(q) {
  const all = guidePlain(q).split(/[^\p{L}\p{N}+.]+/u).filter(Boolean), words = all.filter(w => !GUIDE_SMALL.has(w));
  if (!words.length) return [];
  const out = [];
  for (const [id, topic, es] of GUIDE) for (const e of es) {
    const name = guidePlain(e.q), rest = guidePlain(`${topic} ${e.a} ${e.k || ''}`);
    // (skins, themes: found by "skin" and "theme", and the other way round)
    const has = (t, w) => t.includes(w) || (w.length > 3 && w.endsWith('s') && t.includes(w.slice(0, -1)));
    const hits = words.filter(w => has(name, w) || has(rest, w)).length;
    if (hits * 2 >= words.length) out.push({ id, topic, e, hits, score: words.filter(w => has(name, w)).length });
  }
  const most = Math.max(0, ...out.map(r => r.hits));
  return out.filter(r => r.hits === most).sort((a, b) => b.score - a.score);
}
/* an answer as HTML: escaped first, then its own few marks */
function guideHtml(a) {
  const line = s => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/\*\*(.+?)\*\*/g, '<b>$1</b>').replace(/`([^`]+)`/g, '<kbd>$1</kbd>')
    .replace(/https:\/\/[\w./-]+/g, u => `<a href="${u}" target="_blank" rel="noopener">${u}</a>`);
  let html = '', list = '';
  const end = () => { if (list) html += `</${list}>`; list = ''; };
  for (const l of a.split('\n')) {
    const m = /^(- |\d+\. )(.*)$/.exec(l);
    if (!m) { end(); if (l) html += `<p>${line(l)}</p>`; continue; }
    const kind = m[1] === '- ' ? 'ul' : 'ol';
    if (list !== kind) { end(); html += `<${kind}>`; list = kind; }
    html += `<li>${line(m[2])}</li>`;
  }
  end(); return html;
}

if (typeof module === 'object' && module.exports) module.exports = { GUIDE, GUIDE_TIPS, guideFind, guideHtml };
else {
  /* what Show me opens */
  const under = (b, items) => { const r = b.getBoundingClientRect(); openMenu({ clientX: r.left, clientY: r.bottom, preventDefault() {}, stopPropagation() {} }, items); };
  const GUIDE_GO = {
    library: () => showWin('lib', true), playlist: () => showWin('pl', true), queue: () => toggleQueueWin(true), mylists: () => toggleMyLists(true),
    eq: () => toggleEqWin(true), viz: () => toggleVizWin(true), milkdrop: () => toggleMilkdrop(true), now: () => { if (!isShown('lyr')) toggleLyrics(); },
    chat: () => (YT.on ? toggleChatWin(true) : showMsg('COMMENTS: YOUTUBE MUSIC OR SOUNDCLOUD', 2500)),
    mini: () => { if (!MINI.on) toggleMini(); }, about: () => showAbout(),
    skinbrowser: () => toggleSkinBrowser(true), size: b => under(b, sizeItems()), service: b => under(b, serviceMenu()),
    menu: b => { const r = b.getBoundingClientRect(); mainMenu({ clientX: r.left, clientY: r.bottom, preventDefault() {}, stopPropagation() {} }); },
  };
  window.guideGo = async (go, b) => {
    if (!go.startsWith('set:')) return GUIDE_GO[go]?.(b);
    const cat = go.slice(4); if (cat) { SETW.cat = cat; LS.set('setCat', cat); }
    SETW.q = $('#set-q').value = ''; toggleSettingsWin(true); if (!cat) $('#set-q').focus();
  };
  window.GUIDE_GO = GUIDE_GO;
  const GW = { cat: 'tips', q: '' }, topics = [GUIDE_TIPS, ...GUIDE];

  window.toggleGuide = (on = !isShown('gd')) => {
    showWin('gd', on); if (!on) return;
    const w = winEl('gd');
    if (!wasMoved('gd')) placeFree(w); else fitOnScreen(w);
    renderGuide(); $('#gd-q').focus();
  };
  const entry = e => {
    const el = document.createElement('div'); el.className = 'gd-entry';
    el.innerHTML = `<h3>${esc(tr(e.q))}</h3><div class="gd-text">${guideHtml(e.a)}</div>`;
    if (e.go) {
      const b = document.createElement('button'); b.className = 'btn gd-go'; b.type = 'button'; b.textContent = tr('Show me');
      b.onclick = ev => { ev.stopPropagation(); guideGo(e.go, b); }; el.append(b);
    }
    return el;
  };
  function renderGuide() {
    const q = GW.q.trim(), box = $('#gd-list'), out = [];
    $('#gd-nav').innerHTML = topics.map(([k, n]) => `<div class="mx-list${!q && k === GW.cat ? ' sel' : ''}" data-k="${k}" tabindex="0" role="tab"><span class="n">${esc(tr(n))}</span></div>`).join('');
    const head = t => { const h = document.createElement('div'); h.className = 'set-head'; h.textContent = tr(t); out.push(h); };
    if (q) {
      let last = '';
      for (const r of guideFind(q)) { if (r.topic !== last) head(last = r.topic); out.push(entry(r.e)); }
      if (!out.length) { const none = document.createElement('div'); none.className = 'mx-empty'; none.textContent = tr('Nothing about that in the guide. Try another word.'); out.push(none); }
    } else { const t = topics.find(t => t[0] === GW.cat) || topics[0]; head(t[1]); out.push(...t[2].map(entry)); }
    box.replaceChildren(...out); box.scrollTop = 0;
  }
  const nav = $('#gd-nav'), box = $('#gd-q');
  const pick = e => { const n = e.target.closest('[data-k]'); if (!n) return; GW.cat = n.dataset.k; GW.q = box.value = ''; renderGuide(); };
  nav.onclick = pick;
  nav.onkeydown = e => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); e.stopPropagation(); pick(e); } };
  box.oninput = () => { GW.q = box.value; renderGuide(); };
  box.onkeydown = e => { if (e.key === 'Escape') { e.stopPropagation(); if (box.value) { GW.q = box.value = ''; renderGuide(); } else toggleGuide(false); } };
  // F1 works everywhere, in a box too
  addEventListener('keydown', e => { if (e.key === 'F1' && !e.ctrlKey && !e.altKey && !document.querySelector('.svc-dlg')) { e.preventDefault(); toggleGuide(); } });
}
