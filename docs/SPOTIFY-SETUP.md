# Spotify in Soranix: first-time setup

For the Rust version on Windows. You do this once; after that, Soranix signs in by itself.

## First: Free or Premium?

| | **Spotify Free** | **Spotify Premium** |
|---|---|---|
| Your account | Free or Premium | Premium only |
| Sound comes from | YouTube Music (the matching song) | Spotify itself, 320 kbps |
| Setup | One sign-in | Three steps, only once |

**Not sure? Start with Free.** You can switch later.

You never type your password in Soranix, only on Spotify's own page. Free needs no Client ID.

## Open the Spotify page

1. Start Soranix. The first time, it asks **which services you use**.
2. Tick **Spotify** (and any others you use) and click **Continue**.
3. If you ticked more than one, a second window opens. Click **Spotify** there.

![Your music services](spotify-setup/1-choose.png)

*Used Soranix before? Right-click the player and pick **Music service > Spotify**. If Spotify isn't in that list, pick **Music services...** and tick it.*

The library window now says **Connect your Spotify account**.

---

## Spotify Free

1. Click the **Spotify Free (YouTube audio)** tab.
2. Click **Sign in with Spotify Free**. A separate browser window opens.
3. Sign in to Spotify in that window, then wait. Soranix notices it by itself.
4. Your Liked Songs appear. Double-click one to play it.

**Done.** Ignore "Or paste sp_dc cookie manually", unless Soranix says it found no supported browser.

![Spotify Free](spotify-setup/2-free.png)

---

## Spotify Premium

Click the **Spotify Premium** tab. There are three steps, from top to bottom. A step gets a ✓ when it's done, and the next one opens by itself. Click a step's name to open it again.

### 1. Link your Spotify app

**Only the first time**, Spotify's small player needs a key:

1. Click **Open the key page**. Accept the terms if it asks, make a key and **copy** it.
2. Come back to Soranix. It takes the key by itself.

![The key, the first time](spotify-setup/3-key.png)

Then link it:

1. Open Spotify with your Premium account and play any song. On a phone, use the same Wi-Fi as the computer, and no VPN.
2. Click the **devices** icon at the bottom right and choose **Soranix Player**. The song goes quiet; that's right.

![Link your Spotify app](spotify-setup/4-link.png)

*Is it not in the list? Click **It isn't in the list? Sign in instead** and sign in on Spotify's page. That links it too.*

### 2. Your Client ID

1. Open **developer.spotify.com/dashboard** and click **Create app**. Tick **Web API**.
2. Add the **Redirect URI** that Soranix shows, exactly.
3. In the app, open **User Management** and add the email of your Spotify account.
4. Copy the app's **Client ID**, paste it in Soranix and click **Save**. Never copy the *Client secret*: Soranix doesn't need it.

![Your Client ID](spotify-setup/5-client-id.png)

### 3. Connect

Click **Connect Spotify**, sign in with the same Premium account and agree, within 3 minutes. Your library opens. Play a song.

> **Keep your key private.** It belongs to your account, so don't send it to anyone or show it in a screenshot. Everyone needs their own.

---

## If something goes wrong

| What you see | What to do |
|---|---|
| "Port 8888 is in use" | Close other music apps (or a second Soranix) and click sign in again. |
| "Spotify sign-in timed out" | Click sign in again and finish within 3 minutes. |
| "This Spotify account has no Premium" | Use the **Spotify Free** tab. |
| "That isn't a key" | Copy the key again on Spotify's page, then come back to Soranix. Or click **Paste it myself**. |
| "Spotify didn't let the player in" | Do step 1 again: open Spotify, play any song and choose **Soranix Player** in the list of devices. |
| "That does not look like a Client ID" | Copy the **Client ID** again, not the app's name or secret. |
| Spotify refuses the sign-in in step 3 | Check the Redirect URI and that your email is under **User Management**. |
| Spotify says "Soranix Player: Unavailable" | Soranix isn't running, or it's still starting. Start it and wait a few seconds. |
| "Spotify's player stopped" | Click **Try again**. If it stops again, click **Remove the key** in step 1 and make a new one. |
| You want another account, or Free instead of Premium | Click **Use another account** on this page and do the steps with the other account, or right-click the player and pick **Spotify mode**. |
