package com.soranix.mobile;

import static org.junit.Assert.*;
import static org.robolectric.Shadows.shadowOf;

import android.app.Activity;
import android.net.Uri;
import android.view.View;
import android.webkit.CookieManager;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.FrameLayout;

import org.junit.Before;
import org.junit.Test;
import org.junit.runner.RunWith;
import org.robolectric.Robolectric;
import org.robolectric.RobolectricTestRunner;
import org.robolectric.annotation.Config;

import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/** HiddenWebs: the hidden YouTube Music and Spotify pages, behind the player. */
@RunWith(RobolectricTestRunner.class)
@Config(sdk = 34)
public class HiddenWebsTest {
    Activity activity;
    FrameLayout parent;
    WebView main;
    HiddenWebs webs;
    final List<String> news = new ArrayList<>();

    @Before public void setUp() {
        activity = Robolectric.buildActivity(Activity.class).setup().get();
        parent = new FrameLayout(activity);
        main = new WebView(activity);
        parent.addView(main);
        activity.setContentView(parent);
        webs = new HiddenWebs(activity, () -> parent, new HiddenWebs.Events() {
            @Override public void nav(String name, String url, boolean loaded) { news.add("nav " + name + " " + url + " " + loaded); }
            @Override public void answer(String id, String json) { news.add("answer " + id + " " + json); }
            @Override public void audio(String name, String data) { news.add("audio " + name + " " + data); }
        });
    }

    // a request the page makes
    static WebResourceRequest request(String url, boolean mainFrame, String accept) {
        return new WebResourceRequest() {
            @Override public Uri getUrl() { return Uri.parse(url); }
            @Override public boolean isForMainFrame() { return mainFrame; }
            @Override public boolean isRedirect() { return false; }
            @Override public boolean hasGesture() { return false; }
            @Override public String getMethod() { return "GET"; }
            @Override public Map<String, String> getRequestHeaders() { Map<String, String> h = new HashMap<>(); if (accept != null) h.put("Accept", accept); return h; }
        };
    }
    WebViewClient client(WebView w) { return shadowOf(w).getWebViewClient(); }

    @Test public void openedOnceBehindThePlayerLoadingItsAddress() {
        WebView w = webs.open("ytm", "https://music.youtube.com/", "Mozilla/5.0 (X11; Linux aarch64) Chrome/158.0.0.0", "");
        assertSame(w, webs.open("ytm", "https://elsewhere.test/", "", ""));
        assertEquals("https://music.youtube.com/", shadowOf(w).getLastLoadedUrl());
        assertNull("no window of its own: it runs unseen", w.getParent());
        assertEquals(View.INVISIBLE, w.getVisibility());
        assertEquals(0f, w.getAlpha(), 0);
        assertTrue(w.getSettings().getJavaScriptEnabled());
        assertEquals("Mozilla/5.0 (X11; Linux aarch64) Chrome/158.0.0.0", w.getSettings().getUserAgentString());
        assertSame(w, webs.get("ytm"));
    }

    // (the player page loads again, a service switch, while a hidden page stays: the new page asks for it, and must be
    //  told the page has loaded already, or it waits out its 20 seconds before every call)
    @Test public void aPageAskedForAgainIsToldWhereItIsAndThatItHasLoaded() {
        WebView w = webs.open("spw", "https://open.spotify.com/", "", "");
        client(w).onPageFinished(w, "https://open.spotify.com/");
        news.clear();
        assertSame(w, webs.open("spw", "https://open.spotify.com/", "", ""));
        assertEquals(java.util.List.of("nav spw https://open.spotify.com/ true"), news);
    }

    @Test public void aPageStillLoadingIsToldSoWhenAskedForAgain() {
        WebView w = webs.open("spw", "https://open.spotify.com/", "", "");
        client(w).onPageStarted(w, "https://open.spotify.com/", null);
        news.clear();
        webs.open("spw", "https://open.spotify.com/", "", "");
        assertEquals(java.util.List.of("nav spw https://open.spotify.com/ false"), news);
    }

    @Test public void thePagesAnswersAndSoundComeBack() throws Exception {
        WebView w = webs.open("ytm", "https://music.youtube.com/", "", "");
        Object bridge = shadowOf(w).getJavascriptInterface("SxHidden");
        bridge.getClass().getMethod("done", String.class, String.class).invoke(bridge, "id-1", "{\"v\":1}");
        bridge.getClass().getMethod("audio", String.class).invoke(bridge, "AAEC");
        assertEquals(List.of("answer id-1 {\"v\":1}", "audio ytm AAEC"), news);
    }

    @Test public void whereThePageIsGoesToThePlayer() {
        WebView w = webs.open("spw", "https://open.spotify.com/", "", "");
        client(w).onPageStarted(w, "https://open.spotify.com/", null);
        client(w).onPageFinished(w, "https://open.spotify.com/");
        client(w).doUpdateVisitedHistory(w, "https://open.spotify.com/collection", false);
        assertEquals(List.of("nav spw https://open.spotify.com/ false", "nav spw https://open.spotify.com/ true", "nav spw https://open.spotify.com/collection false"), news);
        assertFalse("its own links stay in it", client(w).shouldOverrideUrlLoading(w, request("https://accounts.spotify.com/", true, null)));
    }

    @Test public void hiddenItLoadsNoPicturesAdsOrTracking() {
        WebView w = webs.open("ytm", "https://music.youtube.com/", "", "");
        WebViewClient c = client(w);
        for (String u : new String[]{ "https://i.ytimg.com/vi/x/hq.jpg", "https://ad.doubleclick.net/x", "https://www.google-analytics.com/collect", "https://music.youtube.com/youtubei/v1/log_event", "https://music.youtube.com/sw.js" }) {
            WebResourceResponse r = c.shouldInterceptRequest(w, request(u, false, null));
            assertNotNull(u, r);
            assertEquals(u, 204, r.getStatusCode());
        }
        assertNotNull("a picture by its Accept header", c.shouldInterceptRequest(w, request("https://lh3.googleusercontent.com/a", false, "image/webp,*/*")));
        assertNull("the page's own scripts and the music", c.shouldInterceptRequest(w, request("https://music.youtube.com/s/player.js", false, "*/*")));
        assertNull("a page itself (even one named .jpg)", c.shouldInterceptRequest(w, request("https://music.youtube.com/a.jpg", true, null)));
    }

    @Test public void shownToSignInItLoadsEverything() {
        WebView w = webs.open("ytm", "https://music.youtube.com/", "", "");
        webs.show("ytm", true);
        assertNull(client(w).shouldInterceptRequest(w, request("https://i.ytimg.com/vi/x/hq.jpg", false, null)));
    }

    @Test public void inFrontToSignInThenBackBehind() {
        WebView w = webs.open("ytm", "https://music.youtube.com/", "", "");
        webs.show("ytm", true);
        assertEquals(View.VISIBLE, w.getVisibility());
        assertEquals(1f, w.getAlpha(), 0);
        assertSame("on the screen, in front of the player", w, parent.getChildAt(parent.getChildCount() - 1));
        webs.show("ytm", false);
        assertEquals(View.INVISIBLE, w.getVisibility());
        assertNull("off the screen, running unseen again", w.getParent());
        webs.show("nothing", true);   // (no such page: nothing happens)
    }

    @Test public void thePageSignedInToGoesBackToRunningUnseenWhenTheScreenGoes() {
        WebView w = webs.open("ytm", "https://music.youtube.com/", "", "");
        webs.show("ytm", true);
        assertNotNull(w.getParent());
        webs.takeOffScreen();
        assertNull(w.getParent());
        assertEquals(View.INVISIBLE, w.getVisibility());
        assertNotNull("still open", webs.get("ytm"));
    }

    @Test public void shownWithNoScreenWaitsButLoadsEverything() {
        HiddenWebs none = new HiddenWebs(activity, () -> null, new HiddenWebs.Events() {
            @Override public void nav(String name, String url, boolean loaded) { }
            @Override public void answer(String id, String json) { }
            @Override public void audio(String name, String data) { }
        });
        WebView w = none.open("ytm", "https://music.youtube.com/", "", "");
        none.show("ytm", true);
        assertNull("nowhere to put it", w.getParent());
        assertEquals(View.INVISIBLE, w.getVisibility());
        assertNull("it loads everything for the sign-in when it does get shown", client(w).shouldInterceptRequest(w, request("https://i.ytimg.com/vi/x/hq.jpg", false, null)));
    }

    @Test public void aPageAndroidStoppedIsDroppedNotTheApp() {
        WebView w = webs.open("ytm", "https://music.youtube.com/", "", "");
        assertTrue("the app isn't taken down with it", client(w).onRenderProcessGone(w, null));
        shadowOf(android.os.Looper.getMainLooper()).idle();
        assertNull(webs.get("ytm"));
        assertTrue(news.contains("nav ytm gone: true"));
    }

    @Test public void closedItsGone() {
        WebView a = webs.open("ytm", "https://music.youtube.com/", "", ""), b = webs.open("spw", "https://open.spotify.com/", "", "");
        webs.close("ytm");
        assertNull(webs.get("ytm"));
        assertNull(a.getParent());
        webs.show("spw", true);
        assertNotNull(b.getParent());
        webs.closeAll();
        assertNull(webs.get("spw"));
        assertNull(b.getParent());
        webs.close("ytm");   // (twice: nothing)
        assertEquals("", webs.url("ytm"));
    }

    @Test public void aScriptRunInThePageAnswersThroughTheBridge() {
        WebView w = webs.open("ytm", "https://music.youtube.com/", "", "");
        String id = webs.run("ytm", "window.__sx.state()");
        String js = shadowOf(w).getLastEvaluatedJavascript();
        assertTrue(js, js.contains("await (window.__sx.state())"));
        assertTrue(js, js.contains("SxHidden.done(\"" + id + "\""));
        assertNull("no such page", webs.run("nothing", "1"));
    }

    @Test public void aScriptRunAsItIs() {
        WebView w = webs.open("ytm", "https://music.youtube.com/", "", "");
        assertTrue(webs.exec("ytm", "window.x = 1"));
        assertEquals("window.x = 1", shadowOf(w).getLastEvaluatedJavascript());
        assertFalse(webs.exec("nothing", "1"));
    }

    @Test public void loadedElsewhereAndTheBrowserNameChanged() {
        WebView w = webs.open("spw", "https://open.spotify.com/", "", "");
        webs.load("spw", "https://accounts.spotify.com/login");
        assertEquals("https://accounts.spotify.com/login", shadowOf(w).getLastLoadedUrl());
        webs.userAgent("spw", "Mozilla/5.0 (X11; Linux x86_64) Chrome/158.0.0.0");
        assertEquals("Mozilla/5.0 (X11; Linux x86_64) Chrome/158.0.0.0", w.getSettings().getUserAgentString());
        webs.load("nothing", "x"); webs.userAgent("nothing", "x");
    }

    @Test public void signedInIsACookie() {
        CookieManager.getInstance().setCookie("https://open.spotify.com", "sp_dc=abc");
        assertTrue(HiddenWebs.hasCookie("https://open.spotify.com", "sp_dc"));
        assertFalse(HiddenWebs.hasCookie("https://open.spotify.com", "sp_key"));
        assertFalse(HiddenWebs.hasCookie("https://nothing.test", "sp_dc"));
    }

    // (signing out, clearCookies, isn't tested here: Robolectric's stand-in cookie store ignores
    //  cookies set to expire, so it can't show them gone. Checked on a device.)
}
