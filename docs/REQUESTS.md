# Music service requests

Counts are for the catalog and playback paths in the Rust player. They count HTTP calls on a successful cold path, before any token renewal, retry, pagination beyond the stated page, or cover downloads. A page is one request unless noted. Librespot's own player connection and audio transfer are outside these HTTP counts. Spotify's catalog client in this build lives in the native desktop crate. The core crate supplies storage and the other service clients.

## Spotify

| Action | Cold requests | What the player reuses |
| --- | --- | --- |
| Start with Spotify selected | Premium uses one OAuth renewal when restoring a saved session. Free can reuse an unexpired session, otherwise it renews. The library loads the profile if its ID or display name is missing, the playlist index one page at a time, and the first Liked Songs page. | Catalog replies are fresh for 10 minutes across restarts. Renewals share one result for the active credential until its renewal time. |
| Sign in and wait on the connection screen | OAuth verifies the account with one profile request. The Spotify library can load the playlist index while the connection completes. Liked Songs loads when the library page is requested. | The profile check seeds the same cache used by the library. |
| Open or return to the library | The existing view stays on a window reopen or Back and Forward. Switching into Spotify or choosing Home loads the sidebar and Liked Songs. | The sidebar shows its in-memory rows while it loads. A fresh index and Liked Songs pages cost zero requests. The sidebar's saved album, podcast and followed artist lists load on demand. |
| Open a playlist, album or podcast from the library | One items, tracks or episodes page. Scrolling or a list too short for the viewport can load more. A denied playlist can fall back to one public preview. | The same pages cost zero requests for 10 minutes. A successful but empty page uses no public preview. Liked Songs claims its next page while it loads. |
| Paste a Spotify link | An OAuth track link can use one track lookup. A short album or an artist's top songs use one public page. A playlist, long album or podcast can also need one authenticated items page. | Public item details and rows stay fresh for 10 minutes. Concurrent opens share the public request. The existing playlist preview cache remembers when a library view had to use public rows. |
| Open an artist | The artist's library page loads one album page. **About the artist** uses MusicBrainz, with a Spotify link as a lookup hint, and keeps its result for the run. | An artist's albums share the same 10-minute catalog cache. A song with a known artist ID can use it directly where offered in the menu. |
| Type a search, then submit | Zero calls while typing. Enter or Search requests the selected type, then loading more or changing type requests another page. | The same query, type and offset are cached for 10 minutes and concurrent identical reads share a response. |
| Choose recent, top or Discover | Recent and Top each load one page. Music Discover loads Top Artists and one genre search, with a second search if there are no songs. Podcast Discover searches for shows. Each Discover search asks for up to 25 results in one web page or up to three OAuth pages. | Recent is fresh for one minute. Top and Discover share the 10-minute catalog cache. |
| Start the next song | Normal Premium playback uses the existing Spotify player connection. Free resolves a YouTube Music match and can prepare the next song there. Spotify Connect sends one play command on a known device, or polls for devices up to five times when the target is unknown or stale. Similar music uses one search page per distinct candidate artist. | Spotify Connect remembers the device during the run. Match IDs and search pages are reused. Device lists and playback commands reflect live state. |
| Edit a library item or explicitly refresh | A write sends the requested change. Playlist edits may need multiple requests for bulk operations. Refresh reloads the active list. | Edits and Refresh expire cached reads so the changed list can be shown. |
| Change collaboration on an owned playlist | One playlist details write. The action uses the owner and collaboration setting already present in the playlist index. | The confirmed choice updates the menu directly. It requires no follow-up reads. |

The existing request queue still applies. It spaces catalog requests by 110 ms, or 350 ms during bulk loads, and allows up to three in flight. Identical requests share one result. Short service waits still pause the queue. Cached replies can be used during a wait for up to 30 days under the existing fallback rules. Signing in with a different account clears the previous account's catalog replies. A busy period can still need a wait from Spotify.

## SoundCloud and YouTube Music

| Service | Common requests and reuse |
| --- | --- |
| SoundCloud | Search submits one page at a time. Opening Likes, a playlist, or artist tracks loads their list on demand and requests more for pagination. Native list reads and searches have a 10-minute cache, and the official client also keeps catalog answers for the run. The current signed-in user ID is reused for library requests. Playing resolves a stream for the track unless the local audio cache can serve it. |
| YouTube Music | Search waits for Enter or Search. Public search and home replies are fresh for 3 hours, artist pages for a day, album and track metadata for up to a week, and ordinary public lists for 10 minutes. Signed-in library reads and continuation pages stay live. The player reuses stream URLs for up to 15 minutes and invalidates them on playback failure. Covers are shared on disk and in memory. |

The loopback fixture in `spotify_auth.rs` counts requests for the profile, playlist index, Liked Songs, owned and public playlists, an empty playlist, search, repeated album links, and artist albums.
