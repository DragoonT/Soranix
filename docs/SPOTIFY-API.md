# Setting Up Soranix's Own Spotify App

Soranix signs in to Spotify Premium using **Authorization Code with PKCE**. It only needs a public **Client ID** and never uses a Client Secret.

## Good to know first (Spotify account limits)

- A **Personal Tier** app (formerly Development Mode) requires the app owner to have **Spotify Premium** and allows at most **5 users** added by hand in Spotify's dashboard.
- One Personal Tier Client ID cannot serve everyone. Serving the public requires Spotify's **Business Tier** (registered business + verification).
- Because of that limit, on Windows every user adds a Client ID of their own in step 2 of the Spotify Premium page (see [SPOTIFY-SETUP.md](SPOTIFY-SETUP.md)). A program built with one (`SORANIX_SPOTIFY_CLIENT_ID`) uses that when the user adds none.
- The shared Client ID is only used for **It isn't in the list? Sign in instead** in step 1, and if Spotify refuses the built-in one for this user.

---

## 1. Create the app in Spotify's Dashboard

1. Open [developer.spotify.com/dashboard](https://developer.spotify.com/dashboard) and sign in with a Spotify Premium account.
2. Click **Create app**.
3. Enter a name (for example `Soranix`) and a short description.
4. Under **Redirect URIs**, add this exact address and click **Add**:
   ```text
   http://127.0.0.1:8888/
   ```
   Do **not** use `localhost` — Spotify only allows explicit loopback IP addresses (`127.0.0.1`).
5. Under **Which API/SDKs are you planning to use?**, check:
   - **Web API**
   - **Web Playback SDK**
6. Accept the terms and click **Save**.
7. Open **Settings -> User Management** and add the name and email of every Spotify account that will sign in with this app (including your own).
8. Open **Settings -> Basic Information** and copy **only the Client ID** (32 hex characters).

### What NOT to copy

- Do **not** click **View client secret**.
- Do **not** copy, save, commit, or paste the **Client Secret** anywhere. Soranix uses PKCE and never asks for or sends a Client Secret.

---

## 2. Build locally with your Client ID

Never hardcode your Client ID into the repository. Pass it as an environment variable when building:

### Windows (PowerShell)

```powershell
$env:SORANIX_SPOTIFY_CLIENT_ID = "your-32-character-client-id"
cargo build --release --locked -p soranix-native
```

### Linux / macOS / Git Bash

```bash
export SORANIX_SPOTIFY_CLIENT_ID="your-32-character-client-id"
cargo build --release --locked -p soranix-native
```

At build time, Soranix checks that `SORANIX_SPOTIFY_CLIENT_ID` is exactly 32 hex characters. If it is empty or invalid, the build ignores it (emitting a warning without printing the value) and falls back cleanly.

---

## 3. Build in GitHub Actions

A Client ID is public by design, so store it as a repository **Variable** (not committed to git):

1. Open your GitHub repository -> **Settings -> Secrets and variables -> Actions**.
2. Switch to the **Variables** tab and click **New repository variable**.
3. Set:
   - **Name:** `SORANIX_SPOTIFY_CLIENT_ID`
   - **Value:** your 32-character Client ID
4. Pass it to your build step in `.github/workflows/*.yml`:
   ```yaml
   env:
     SORANIX_SPOTIFY_CLIENT_ID: ${{ vars.SORANIX_SPOTIFY_CLIENT_ID }}
   ```

---

## 4. What to do if a secret or token ever leaks

### If your app's Client Secret was exposed

1. Open [developer.spotify.com/dashboard](https://developer.spotify.com/dashboard) -> your app -> **Settings -> Basic Information**.
2. Click **Rotate** on the Client Secret immediately. This invalidates the leaked secret right away.
3. Delete the secret from any local file or log. If it was committed locally, remove it from git history before pushing.

### If a user token or `sp_dc` cookie was exposed

1. In Soranix, click **Log out** in the Spotify sidebar to clear the local locked store.
2. Open [spotify.com/account/apps](https://www.spotify.com/account/apps/) and click **Remove Access** next to the app.
3. If an `sp_dc` browser cookie leaked, also click **Sign out everywhere** on your Spotify account page.
4. Sign in again to issue fresh tokens.
