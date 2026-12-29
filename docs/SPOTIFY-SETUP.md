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

On Windows, click the **Spotify Premium** tab. A tick marks a finished step and the next step opens by itself. Click a step's name to read it again.

### 1. Your Client ID

1. Click **Open Spotify for Developers**, then **Create app**. Enter a name and description and select **Web API**.
2. Use **Copy** to copy the exact Redirect URI, `http://127.0.0.1:8888/`. Add it in Spotify and save the app.
3. Open **User Management** and add your Spotify account's email address.
4. Copy the app's **Client ID**, paste it in Soranix and click **Save**.

### 2. Open Spotify

Play a song in the Spotify app and open **Connect to a device**. If you use a phone, connect it to the same Wi-Fi as the computer. Then click **Devices are open** in Soranix.

### 3. Choose Soranix Player

If Soranix asks for a player key, click **Open the key page**, make a key and copy it. Return to Soranix to save it, or use **Paste it myself**. Click **Start it** and choose **Soranix Player** under **Connect to a device** in Spotify. Soranix advances when it sees the player connect.

### 4. Connect Spotify

Click **Connect Spotify**, sign in with the same Premium account and allow access in your browser within three minutes. If you close the browser early, click **Cancel** in Soranix and try **Connect Spotify** again.

### 5. You’re done

Click **Go to my library**. Soranix reconnects automatically the next time it starts, even with the Spotify app closed.

> **Keep your key private.** It belongs to your account, so don't send it to anyone or show it in a screenshot. Everyone needs their own.

On Linux and macOS, click **Connect Spotify** on the **Spotify Premium** tab and authorize in your browser. Use **Use my own Developer Client ID** to enter your own app details.

---

## If something goes wrong

| What you see | What to do |
|---|---|
| "Port 8888 is in use" | Close the other app using that port and click **Connect Spotify** again. |
| "Spotify sign-in timed out" | Click **Connect Spotify** again and finish within three minutes. |
| "This Spotify account has no Premium" | Use the **Spotify Free** tab. |
| "That isn't a key" | Copy the key again on Spotify's page, then come back to Soranix. Or click **Paste it myself**. |
| "Spotify didn't let the player in" | Open **Connect to a device** in Spotify and choose **Soranix Player** again. |
| "Check the Client ID" | Copy the **Client ID** from the Spotify developer dashboard again. |
| Spotify refuses the sign-in in step 4 | Check the Redirect URI and that your email is under **User Management**. Return to Soranix and try **Connect Spotify** again. |
| Spotify says "Soranix Player: Unavailable" | Click **Start it** in step 3 and wait a few seconds. Check that both devices use the same network. |
| "Spotify's player stopped" | Click **Start it** again. If it keeps stopping, click **Remove the key** in step 3 and make a new one. |
| You want another account, or Free instead of Premium | Click **Use another account** on this page and do the steps with the other account, or right-click the player and pick **Spotify mode**. |
