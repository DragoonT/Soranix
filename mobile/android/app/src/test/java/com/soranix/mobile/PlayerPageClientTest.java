package com.soranix.mobile;

import static org.junit.Assert.*;
import static org.mockito.Mockito.*;
import static org.robolectric.Shadows.shadowOf;

import android.app.Activity;
import android.net.Uri;
import android.os.Looper;
import android.webkit.PermissionRequest;
import android.webkit.WebResourceError;
import android.webkit.WebResourceRequest;
import android.webkit.WebView;

import androidx.webkit.WebViewAssetLoader;

import android.webkit.WebResourceResponse;

import org.junit.Before;
import org.junit.Test;
import org.junit.runner.RunWith;
import org.robolectric.Robolectric;
import org.robolectric.RobolectricTestRunner;
import org.robolectric.annotation.Config;

import java.time.Duration;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;

/** PlayerPageClient: the player page's own rules on its web view. */
@RunWith(RobolectricTestRunner.class)
@Config(sdk = 34)
public class PlayerPageClientTest {
    WebView view;
    final List<String> loads = new ArrayList<>();   // (every page the web view was asked to load)
    PageBridge bridge;
    PlayerPageClient client;
    int startedAgain;
    final List<String> askedFor = new ArrayList<>();       // (the app's files the page asked for)
    final List<Uri> outside = new ArrayList<>();           // (addresses sent to the phone's browser)

    @Before public void setUp() {
        Activity a = Robolectric.buildActivity(Activity.class).setup().get();
        view = new WebView(a) { @Override public void loadUrl(String u) { loads.add(u); } };
        a.setContentView(view);   // (on screen, as the player's page is: a view's posts wait until then)
        bridge = new PageBridge(js -> { }, (p, m, args, r) -> { });
        WebViewAssetLoader files = new WebViewAssetLoader.Builder().setDomain("127.0.0.1")
                .addPathHandler("/", path -> { askedFor.add(path); return new WebResourceResponse("text/plain", "utf-8", new java.io.ByteArrayInputStream(path.getBytes())); }).build();
        client = new PlayerPageClient(files, bridge, new PageRetry(), () -> startedAgain++, outside::add);
    }
    void idle(long ms) { shadowOf(Looper.getMainLooper()).idleFor(Duration.ofMillis(ms)); }

    static WebResourceRequest request(String url, boolean mainFrame, boolean redirect) {
        return new WebResourceRequest() {
            @Override public Uri getUrl() { return Uri.parse(url); }
            @Override public boolean isForMainFrame() { return mainFrame; }
            @Override public boolean isRedirect() { return redirect; }
            @Override public boolean hasGesture() { return false; }
            @Override public String getMethod() { return "GET"; }
            @Override public Map<String, String> getRequestHeaders() { return Map.of(); }
        };
    }
    static WebResourceError refused() {
        WebResourceError e = mock(WebResourceError.class);
        when(e.getDescription()).thenReturn("net::ERR_CONNECTION_REFUSED");
        return e;
    }

    // ---------------------------------------------------------------- Spotify's sign-in coming back

    @Test public void spotifysSignInComingBackIsOpenedByTheApp() {
        assertTrue(client.shouldOverrideUrlLoading(view, request("https://127.0.0.1/?code=AQB&state=x", true, true)));
        idle(10);
        assertEquals("the app's own page, with the code", List.of("https://127.0.0.1/?code=AQB&state=x"), loads);
    }

    @Test public void thePlayerPageItselfAndSpotifysSignInStayInTheWebView() {
        assertFalse("a link in the page", client.shouldOverrideUrlLoading(view, request("https://127.0.0.1/?code=x", true, false)));
        assertFalse("Spotify's sign-in", client.shouldOverrideUrlLoading(view, request("https://accounts.spotify.com/authorize?x=1", true, true)));
        assertFalse("Spotify's challenge", client.shouldOverrideUrlLoading(view, request("https://challenge.spotify.com/c", true, false)));
        assertFalse("Spotify's site", client.shouldOverrideUrlLoading(view, request("https://www.spotify.com/account", true, false)));
        assertFalse("not the page itself: a frame inside it", client.shouldOverrideUrlLoading(view, request("https://elsewhere.test/frame", false, true)));
        idle(10);
        assertEquals(List.of(), loads);
        assertEquals(List.of(), outside);
    }

    @Test public void anyOtherWebAddressOpensInThePhonesBrowser() {
        assertTrue(client.shouldOverrideUrlLoading(view, request("https://skins.webamp.org/", true, false)));
        assertTrue("a page opened by window.open", client.shouldOverrideUrlLoading(view, request("https://github.com/mixooo/Soranix/releases", true, false)));
        assertTrue(client.shouldOverrideUrlLoading(view, request("http://plain.test/", true, false)));
        assertTrue("a look-alike of a site that stays", client.shouldOverrideUrlLoading(view, request("https://accounts.spotify.com.evil.test/", true, false)));
        assertTrue("not over plain http", client.shouldOverrideUrlLoading(view, request("http://accounts.spotify.com/", true, false)));
        assertEquals(List.of("https://skins.webamp.org/", "https://github.com/mixooo/Soranix/releases", "http://plain.test/",
                "https://accounts.spotify.com.evil.test/", "http://accounts.spotify.com/"), outside.stream().map(Uri::toString).collect(java.util.stream.Collectors.toList()));
    }

    @Test public void mailAndPhoneLinksGoToTheirApps_otherSchemesAreDropped() {
        assertTrue(client.shouldOverrideUrlLoading(view, request("mailto:someone@example.test", true, false)));
        assertTrue(client.shouldOverrideUrlLoading(view, request("tel:5551234", true, false)));
        assertTrue("cancelled, not opened", client.shouldOverrideUrlLoading(view, request("intent://x#Intent;end", true, false)));
        assertTrue(client.shouldOverrideUrlLoading(view, request("javascript:alert(1)", true, false)));
        assertEquals(2, outside.size());
    }

    // ---------------------------------------------------------------- the app's files

    @Test public void theRootIsTheIndexAndEverythingElseItsOwnFile() {
        assertNotNull(client.shouldInterceptRequest(view, request("https://127.0.0.1/", true, false)));
        assertNotNull(client.shouldInterceptRequest(view, request("https://127.0.0.1/?code=abc", true, false)));
        assertNotNull(client.shouldInterceptRequest(view, request("https://127.0.0.1/app.js", false, false)));
        assertNotNull(client.shouldInterceptRequest(view, request("https://127.0.0.1/skins/list.json", false, false)));
        assertEquals(List.of("index.html", "index.html", "app.js", "skins/list.json"), askedFor);
    }

    @Test public void otherSitesAreNotTheAppsToServe() {
        assertNull(client.shouldInterceptRequest(view, request("https://open.spotify.com/", true, false)));
        assertNull(client.shouldInterceptRequest(view, request("https://127.0.0.1.evil.test/app.js", false, false)));
        assertEquals(List.of(), askedFor);
    }

    // ---------------------------------------------------------------- a new document

    @Test public void aNewPageForgetsWhatTheOldOneListenedTo() {
        bridge.listen("App", "backButton");
        client.onPageStarted(view, "https://accounts.spotify.com/", null);
        assertTrue("another site's page isn't the player page", bridge.listening("App", "backButton"));
        client.onPageStarted(view, "https://127.0.0.1/", null);
        assertFalse(bridge.listening("App", "backButton"));
    }

    // ---------------------------------------------------------------- a page that failed to load

    void failed() {
        client.onPageStarted(view, "https://127.0.0.1/", null);
        client.onReceivedError(view, request("https://127.0.0.1/", true, false), refused());
        client.onPageFinished(view, "https://127.0.0.1/");   // (the web view's own error page)
    }

    @Test public void aFailedPageIsLoadedAgainAfterPausesThreeTimesAtMost() {
        failed(); idle(250);  assertEquals("not at once", 0, loads.size());
        idle(60);             assertEquals("after 0.3 s", 1, loads.size());
        failed(); idle(950);  assertEquals(1, loads.size());
        idle(60);             assertEquals("after 1 s", 2, loads.size());
        failed(); idle(2950); assertEquals(2, loads.size());
        idle(60);             assertEquals("after 3 s", 3, loads.size());
        failed(); idle(10000); assertEquals("then left: not reloaded forever", 3, loads.size());
        assertTrue(loads.stream().allMatch("https://127.0.0.1/"::equals));
    }

    @Test public void aPageThatLoadedStartsTheCountAgain() {
        for (int i = 0; i < 3; i++) { failed(); idle(3100); }
        client.onPageStarted(view, "https://127.0.0.1/", null);
        client.onPageFinished(view, "https://127.0.0.1/");   // (loaded, no error)
        client.onReceivedError(view, request("https://127.0.0.1/", true, false), refused());
        idle(400);
        assertEquals("the first, short pause again", 4, loads.size());
    }

    @Test public void otherPagesFailuresArentRetried() {
        client.onReceivedError(view, request("https://cdn.test/a.js", false, false), refused());
        client.onReceivedError(view, request("https://accounts.spotify.com/", true, false), refused());
        client.onPageStarted(view, "https://accounts.spotify.com/", null);
        client.onPageFinished(view, "https://accounts.spotify.com/");
        idle(5000);
        assertEquals(List.of(), loads);
    }

    // ---------------------------------------------------------------- Android stopping the page

    @Test public void thePageStoppedByAndroidStartsAgainNotTheApp() {
        assertTrue("handled: the app isn't taken down", client.onRenderProcessGone(view, null));
        assertEquals(1, startedAgain);
    }

    // ---------------------------------------------------------------- protected audio

    static final class Asked extends PermissionRequest {
        final String[] wants; String[] granted;
        Asked(String... wants) { this.wants = wants; }
        @Override public Uri getOrigin() { return Uri.parse("https://open.spotify.com"); }
        @Override public String[] getResources() { return wants; }
        @Override public void grant(String[] r) { granted = r; }
        @Override public void deny() { }
    }

    @Test public void spotifysProtectedAudioIsAllowed() {
        Asked a = new Asked(PermissionRequest.RESOURCE_PROTECTED_MEDIA_ID);
        assertTrue(PlayerPageClient.grantsProtectedMedia(a));
        assertArrayEquals(new String[]{ PermissionRequest.RESOURCE_PROTECTED_MEDIA_ID }, a.granted);
    }

    @Test public void theCameraOrMicrophoneIsntGrantedHere() {
        Asked a = new Asked(PermissionRequest.RESOURCE_VIDEO_CAPTURE, PermissionRequest.RESOURCE_AUDIO_CAPTURE);
        assertFalse(PlayerPageClient.grantsProtectedMedia(a));
        assertNull(a.granted);
    }
}
