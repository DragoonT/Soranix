package com.soranix.mobile;

import android.graphics.Bitmap;
import android.net.Uri;
import android.webkit.PermissionRequest;
import android.webkit.RenderProcessGoneDetail;
import android.webkit.WebResourceError;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;
import android.webkit.WebView;
import android.webkit.WebViewClient;

import androidx.webkit.WebViewAssetLoader;

import java.util.Arrays;
import java.util.HashSet;
import java.util.Set;
import java.util.function.Consumer;

/**
 * The player page's web view client (PageHost puts it on the page's web view): the app's own files
 * at https://127.0.0.1/, where links go (inside the app, or the phone's browser), Spotify's sign-in
 * coming back, a page that failed to load, and Android stopping the page's process. (The first two
 * were Capacitor's.)
 */
class PlayerPageClient extends WebViewClient {
    static final String PAGE = "https://127.0.0.1/";
    static final String HOST = "127.0.0.1";
    /** Sites the player page may go to itself (Spotify's sign-in); every other address opens in the phone's browser. */
    static final Set<String> STAYS = new HashSet<>(Arrays.asList("accounts.spotify.com", "challenge.spotify.com", "www.spotify.com"));

    private final WebViewAssetLoader files;
    private final PageBridge bridge;
    private final PageRetry retry;
    private final Runnable startAgain;
    private final Consumer<Uri> openOutside;

    /** files: the app's pages and scripts; startAgain: the player page made again (PageHost.restart);
     *  openOutside: an address for the phone's browser. */
    PlayerPageClient(WebViewAssetLoader files, PageBridge bridge, PageRetry retry, Runnable startAgain, Consumer<Uri> openOutside) {
        this.files = files;
        this.bridge = bridge;
        this.retry = retry;
        this.startAgain = startAgain;
        this.openOutside = openOutside;
    }

    // The app's own files, as if a server at https://127.0.0.1 had them (the page's address is the
    // root: Spotify's sign-in sends the browser back to exactly that, and the page keeps its
    // storage under it)
    @Override
    public WebResourceResponse shouldInterceptRequest(WebView view, WebResourceRequest request) {
        Uri u = request.getUrl();
        if (!HOST.equals(u.getHost())) return null;
        if ("/".equals(u.getPath())) u = u.buildUpon().path("/index.html").build();
        return files.shouldInterceptRequest(u);
    }

    // Android can stop the page's process to free memory (on small devices, while the hidden
    // pages play). Left alone, the whole app goes down with it, and a few of those in a row get
    // the app blocked from starting (a white screen until the device restarts). Instead the
    // player page starts again (the music too, from Soranix's saved state), and the hidden
    // pages are rebuilt when they're next asked for.
    @Override
    public boolean onRenderProcessGone(WebView view, RenderProcessGoneDetail detail) {
        android.util.Log.w("Soranix", "page process gone (crashed: " + (detail != null && detail.didCrash()) + "): starting again");
        startAgain.run();
        return true;
    }

    // Spotify's sign-in sends the page back to https://127.0.0.1/?code=... with a redirect, and
    // the app never gets to serve a redirect's address (shouldInterceptRequest isn't asked): the
    // web view looks for a real server there, "connection refused". The retry below races the
    // error page and doesn't always win (it lost on a Galaxy Tab S6 Lite, web view 158). Caught
    // here instead, before it leaves, and opened by the app itself: the app's page every time,
    // and the sign-in ends.
    //
    // Where a link goes: the player page itself and Spotify's sign-in stay in the web view; any
    // other web address (an artist's page, a skin museum, the releases page) opens in the phone's
    // browser, as Capacitor's client did. (Not in the web view: it has no address bar, no way back.)
    @Override
    public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest request) {
        Uri uri = request.getUrl();
        String u = uri.toString();
        if (request.isForMainFrame() && request.isRedirect() && u.startsWith(PAGE)) {
            android.util.Log.i("Soranix", "sent back to the player page: opening it");
            view.post(() -> view.loadUrl(u));
            return true;
        }
        if (!request.isForMainFrame()) return false;   // (a frame inside the page: the page's own business)
        String scheme = uri.getScheme() == null ? "" : uri.getScheme();
        String host = uri.getHost() == null ? "" : uri.getHost();
        if (scheme.equals("https") && (host.equals(HOST) || STAYS.contains(host))) return false;
        if (scheme.equals("http") || scheme.equals("https") || scheme.equals("mailto") || scheme.equals("tel")) openOutside.accept(uri);
        return true;   // (cancelled here, either way)
    }

    // The player page failing to load: loaded again after a pause, three times at most
    // (PageRetry), not forever
    @Override
    public void onPageStarted(WebView view, String url, Bitmap favicon) {
        if (url.startsWith(PAGE)) { retry.started(); bridge.reset(); }   // (a new document: what the old one listened to is gone)
        super.onPageStarted(view, url, favicon);
    }

    @Override
    public void onPageFinished(WebView view, String url) {
        if (url.startsWith(PAGE)) retry.finished();
        super.onPageFinished(view, url);
    }

    @Override
    public void onReceivedError(WebView view, WebResourceRequest request, WebResourceError error) {
        String u = request.getUrl().toString();
        if (request.isForMainFrame() && u.startsWith(PAGE)) {
            retry.failed();
            long wait = retry.next();
            android.util.Log.w("Soranix", "the player page didn't load (" + (error == null ? "" : error.getDescription()) + ")" + (wait < 0 ? ": no more tries" : ": again in " + wait + " ms"));
            if (wait >= 0) { view.postDelayed(() -> view.loadUrl(u), wait); return; }
        }
        super.onReceivedError(view, request, error);
    }

    /** Spotify's player plays protected (DRM) audio, and the web view asks the app first: that is
     *  allowed (true: granted); anything else asked (camera, microphone...) is not the player page's. */
    static boolean grantsProtectedMedia(PermissionRequest request) {
        for (String r : request.getResources()) {
            if (PermissionRequest.RESOURCE_PROTECTED_MEDIA_ID.equals(r)) {
                request.grant(new String[]{PermissionRequest.RESOURCE_PROTECTED_MEDIA_ID});
                return true;
            }
        }
        return false;
    }
}
