package com.soranix.mobile;

import static org.junit.Assert.*;
import static org.robolectric.Shadows.shadowOf;

import android.app.Activity;
import android.content.ContextWrapper;
import android.net.Uri;
import android.os.Looper;
import android.webkit.ValueCallback;
import android.webkit.WebChromeClient;
import android.webkit.WebView;
import android.widget.FrameLayout;

import org.json.JSONObject;
import org.junit.After;
import org.junit.Before;
import org.junit.Test;
import org.junit.runner.RunWith;
import org.robolectric.Robolectric;
import org.robolectric.RobolectricTestRunner;
import org.robolectric.RuntimeEnvironment;
import org.robolectric.annotation.Config;

import java.util.ArrayList;
import java.util.List;

/** PageHost: the player page the app owns (and a screen borrows). */
@RunWith(RobolectricTestRunner.class)
@Config(sdk = 34)
public class PageHostTest {
    /** A screen: a layout, and a record of what the page asked of its window. */
    static final class FakeScreen implements PageHost.Screen {
        final Activity activity; final FrameLayout root;
        int minimized; final List<String> permissions = new ArrayList<>(); final List<ValueCallback<Uri[]>> files = new ArrayList<>();
        boolean canChoose = true; Runnable lastDone;
        FakeScreen() {
            activity = Robolectric.buildActivity(Activity.class).setup().get();
            root = new FrameLayout(activity);
            activity.setContentView(root);
        }
        @Override public FrameLayout root() { return root; }
        @Override public Activity activity() { return activity; }
        @Override public void minimize() { minimized++; }
        @Override public void requestPermission(String permission, Runnable done) { permissions.add(permission); lastDone = done; }
        @Override public boolean chooseFile(ValueCallback<Uri[]> result, WebChromeClient.FileChooserParams params) { files.add(result); return canChoose; }
    }

    PageHost host;
    final List<NativeHttpTest.Srv> servers = new ArrayList<>();

    @Before public void setUp() {
        PageHost.forgetForTests();
        host = PageHost.get(RuntimeEnvironment.getApplication());
    }
    @After public void tearDown() { for (NativeHttpTest.Srv s : servers) s.stop(); PageHost.forgetForTests(); }

    void idle() { shadowOf(Looper.getMainLooper()).idle(); }
    String lastScript() { return shadowOf(host.page()).getLastEvaluatedJavascript(); }
    /** Calls as the page does (the web view's own thread), and waits for the answer's script. */
    String ask(String id, String plugin, String method, String args) throws Exception {
        host.bridge.call(id, plugin, method, args);
        for (int i = 0; i < 200; i++) {
            idle();
            String js = lastScript();
            if (js != null && js.startsWith("__sxHost.reply(\"" + id + "\"")) return js;
            Thread.sleep(15);
        }
        fail("no answer to " + plugin + "." + method);
        return null;
    }

    // ---------------------------------------------------------------- the page

    @Test public void thePageLoadsTheAppsAddressWithTheLineToAndroid() {
        WebView p = host.page();
        assertEquals("https://127.0.0.1/", shadowOf(p).getLastLoadedUrl());
        assertNotNull(shadowOf(p).getJavascriptInterface("SxBridge"));
        assertTrue(p.getSettings().getJavaScriptEnabled());
        assertTrue(p.getSettings().getDomStorageEnabled());
        assertFalse("music starts without a tap", p.getSettings().getMediaPlaybackRequiresUserGesture());
        assertFalse("the app's files only through the client", p.getSettings().getAllowFileAccess());
        assertTrue(shadowOf(p).getWebViewClient() instanceof PlayerPageClient);
    }

    @Test public void thereIsOneHostPerProcess() {
        assertSame(host, PageHost.get(RuntimeEnvironment.getApplication()));
        assertSame(host, PageHost.peek());
    }

    // ---------------------------------------------------------------- a screen borrowing the page

    @Test public void aScreenShowsThePageAndLetsItGo() {
        FakeScreen s = new FakeScreen();
        WebView p = host.page();
        assertNull("the page is its own: no window needed", p.getParent());
        host.attach(s);
        assertSame(s.root, p.getParent());
        assertSame("dialogs and the keyboard need the screen", s.activity, ((ContextWrapper) p.getContext()).getBaseContext());
        host.detach(s);
        assertNull(p.getParent());
        assertSame(RuntimeEnvironment.getApplication(), ((ContextWrapper) p.getContext()).getBaseContext());
        assertSame("the same page: it kept running", p, host.page());
    }

    @Test public void theNextScreenTakesThePageAndTheLastOneLettingGoDoesNothing() {
        FakeScreen a = new FakeScreen(), b = new FakeScreen();
        host.attach(a);
        host.attach(b);
        assertSame(b.root, host.page().getParent());
        host.detach(a);   // (the first one closing after the second opened)
        assertSame("still on the second", b.root, host.page().getParent());
        assertSame(b, host.screen());
        host.detach(b);
        assertNull(host.screen());
    }

    @Test public void thePageStartedAgainIsANewOneOnTheSameScreen() {
        FakeScreen s = new FakeScreen();
        host.attach(s);
        WebView old = host.page();
        host.bridge.listen("App", "backButton");
        host.restart();
        assertNotSame(old, host.page());
        assertNull(old.getParent());
        assertSame("shown again where the old one was", s.root, host.page().getParent());
        assertEquals("https://127.0.0.1/", shadowOf(host.page()).getLastLoadedUrl());
        assertFalse("what the old page listened to is gone", host.bridge.listening("App", "backButton"));
    }

    @Test public void thePageStartedAgainWithNoScreenIsJustANewOne() {
        WebView old = host.page();
        host.restart();
        assertNotSame(old, host.page());
        assertNull(host.page().getParent());
    }

    // ---------------------------------------------------------------- what the page asks of Android

    @Test public void aNativeCallIsAnsweredFromNativeApi() throws Exception {
        String js = ask("a:1", "SoranixNative", "relayAllow", "{\"host\":\"Music.Test:4533\"}");
        assertTrue(js, js.contains(",true,"));
        assertTrue(AudioRelay.extraHosts.contains("music.test:4533"));
    }

    @Test public void aMethodThatDoesNotExistIsRefused() throws Exception {
        String js = ask("a:2", "SoranixNative", "nothingHere", "{}");
        assertTrue(js, js.contains(",false,"));
        assertTrue(js, js.contains("UnknownMethod"));
    }

    @Test public void aPluginThatDoesNotExistIsRefused() throws Exception {
        String js = ask("a:3", "Camera", "takePhoto", "{}");
        assertTrue(js, js.contains(",false,"));
        assertTrue(js, js.contains("UnknownPlugin"));
    }

    @Test public void minimizingGoesToTheOpenScreen() throws Exception {
        FakeScreen s = new FakeScreen();
        host.attach(s);
        String js = ask("a:4", "App", "minimizeApp", "{}");
        assertTrue(js, js.contains(",true,"));
        idle();
        assertEquals(1, s.minimized);
    }

    @Test public void minimizingWithNoScreenIsNothing() throws Exception {
        assertTrue(ask("a:5", "App", "minimizeApp", "{}").contains(",true,"));
    }

    @Test public void anotherAppMethodIsRefused() throws Exception {
        assertTrue(ask("a:6", "App", "exitApp", "{}").contains(",false,"));
    }

    @Test public void aWebRequestIsMadeAndAnswered() throws Exception {
        NativeHttpTest.Srv srv = new NativeHttpTest.Srv();
        servers.add(srv);
        srv.createContext("/hello", x -> NativeHttpTest.send(x, 200, "text/plain", "world".getBytes()));
        srv.start();
        String js = ask("h:1", "CapacitorHttp", "request", "{\"url\":\"http://127.0.0.1:" + srv.port() + "/hello\",\"method\":\"GET\"}");
        assertTrue(js, js.contains(",true,"));
        assertTrue(js, js.contains("world"));
        assertTrue(js, js.contains("\\\"status\\\":200"));
    }

    @Test public void aVerbMethodMakesThatRequest() throws Exception {
        NativeHttpTest.Srv srv = new NativeHttpTest.Srv();
        servers.add(srv);
        final String[] seen = new String[1];
        srv.createContext("/p", x -> { seen[0] = x.method + " " + new String(x.body); NativeHttpTest.send(x, 200, "text/plain", "ok".getBytes()); });
        srv.start();
        ask("h:2", "CapacitorHttp", "post", "{\"url\":\"http://127.0.0.1:" + srv.port() + "/p\",\"data\":\"body\"}");
        assertEquals("POST body", seen[0]);
        assertTrue(ask("h:3", "CapacitorHttp", "fetchAll", "{}").contains(",false,"));
    }

    @Test public void aWebRequestThatCantBeMadeIsRefusedWithWhy() throws Exception {
        String js = ask("h:4", "CapacitorHttp", "request", "{\"url\":\"http://127.0.0.1:1/nothing\",\"connectTimeout\":2000}");
        assertTrue(js, js.contains(",false,"));
        assertTrue(js, js.contains("code"));
    }

    // ---------------------------------------------------------------- what Android tells the page

    @Test public void theLockScreensButtonsReachThePageThatListens() {
        PlaybackService.listener.onAction("pause", 0);
        idle();
        assertNull("the page isn't listening yet", lastScript());
        host.bridge.listen("SoranixNative", "media");
        PlaybackService.listener.onAction("seekto", 61500);
        idle();
        String js = lastScript();
        assertTrue(js, js.startsWith("__sxHost.emit(\"SoranixNative\",\"media\""));
        assertTrue(js, js.contains("seekto"));
        assertTrue(js, js.contains("61500"));
    }

    // ---------------------------------------------------------------- what needs a window

    @Test public void aPermissionIsAskedOnTheScreenAndTheCallCarriesOn() throws Exception {
        FakeScreen s = new FakeScreen();
        host.attach(s);
        NativeApiTest.TCall c = NativeApiTest.call("phoneMusic");
        host.api.handle("phoneMusic", c);
        idle();
        assertEquals(List.of(android.Manifest.permission.READ_MEDIA_AUDIO), s.permissions);
        assertFalse("waits for the answer", c.done);
        s.lastDone.run();   // (still not allowed)
        assertTrue(c.refused, c.refused.contains("Permissions"));
    }

    @Test public void withNoScreenThePermissionIsNotAskedAndTheCallSaysSo() {
        NativeApiTest.TCall c = NativeApiTest.call("meterStart");
        host.api.handle("meterStart", c);
        idle();
        assertTrue("answered at once", c.done);
        assertEquals("denied", c.answer.getString("why"));
    }

    @Test public void thePermissionNamesAreAndroids() {
        assertEquals(android.Manifest.permission.RECORD_AUDIO, PageHost.permissionOf("microphone"));
        assertEquals(android.Manifest.permission.READ_MEDIA_AUDIO, PageHost.permissionOf("music"));
        assertEquals(android.Manifest.permission.READ_EXTERNAL_STORAGE, PageHost.permissionOf("storage"));
    }

    @Test public void theFilePickerIsTheScreensAndNothingWithoutOne() {
        WebChromeClient c = shadowOf(host.page()).getWebChromeClient();
        final List<Uri[]> got = new ArrayList<>();
        ValueCallback<Uri[]> cb = got::add;
        assertTrue(c.onShowFileChooser(host.page(), cb, null));
        assertEquals("no screen: nothing chosen, and the page is told", 1, got.size());
        assertNull(got.get(0));

        FakeScreen s = new FakeScreen();
        host.attach(s);
        assertTrue(c.onShowFileChooser(host.page(), cb, null));
        assertEquals("the screen has it", 1, s.files.size());
        assertEquals(1, got.size());

        s.canChoose = false;
        assertTrue(c.onShowFileChooser(host.page(), cb, null));
        assertEquals("the screen couldn't: the page is told", 2, got.size());
    }

    @Test public void onlyProtectedAudioIsGrantedToThePage() {
        WebChromeClient c = shadowOf(host.page()).getWebChromeClient();
        PlayerPageClientTest.Asked camera = new PlayerPageClientTest.Asked(android.webkit.PermissionRequest.RESOURCE_VIDEO_CAPTURE);
        c.onPermissionRequest(camera);
        assertNull(camera.granted);
        PlayerPageClientTest.Asked drm = new PlayerPageClientTest.Asked(android.webkit.PermissionRequest.RESOURCE_PROTECTED_MEDIA_ID);
        c.onPermissionRequest(drm);
        assertNotNull(drm.granted);
    }

    @Test public void aWebRequestGoesOutUnderJavasOwnNameNotTheWebViewsChrome() throws Exception {
        NativeHttpTest.Srv srv = new NativeHttpTest.Srv();
        servers.add(srv);
        final String[] ua = new String[1];
        srv.createContext("/who", x -> { ua[0] = x.req.get("user-agent"); NativeHttpTest.send(x, 200, "text/plain", "ok".getBytes()); });
        srv.start();
        ask("u:1", "CapacitorHttp", "request", "{\"url\":\"http://127.0.0.1:" + srv.port() + "/who\"}");
        assertNotNull(ua[0]);
        assertFalse("not a browser's name (Pandora refuses it)", ua[0].contains("Mozilla") || ua[0].contains("Chrome"));
    }
}
