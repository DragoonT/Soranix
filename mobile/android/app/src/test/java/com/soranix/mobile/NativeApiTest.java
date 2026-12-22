package com.soranix.mobile;

import static org.junit.Assert.*;
import static org.robolectric.Shadows.shadowOf;

import android.content.Intent;
import android.os.Looper;
import android.webkit.CookieManager;
import android.webkit.WebView;
import android.widget.FrameLayout;

import androidx.appcompat.app.AppCompatActivity;


import org.junit.Before;
import org.junit.Test;
import org.junit.runner.RunWith;
import org.robolectric.Robolectric;
import org.robolectric.RobolectricTestRunner;
import org.robolectric.annotation.Config;

import android.provider.MediaStore;

import org.json.JSONObject;

import java.util.ArrayList;
import java.util.HashSet;
import java.util.List;
import java.util.Set;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

import javax.crypto.Cipher;
import javax.crypto.spec.SecretKeySpec;

/** NativeApi: what the page asks of the app's Java side (the calls of SoranixNative). */
@RunWith(RobolectricTestRunner.class)
@Config(sdk = 34)
public class NativeApiTest {

    /** A call from the page: its answer kept (resolved, or the reason it was refused). */
    static class TCall extends Call {
        final String method;
        volatile Json answer; volatile String refused; volatile boolean done;
        TCall(String method, JSONObject data) { super(data, null); this.method = method; }
        @Override void resolve(JSONObject data) { answer = data == null ? new Json() : Json.from(data); done = true; }
        @Override void resolve() { resolve(null); }
        @Override void reject(String msg) { refused = msg; done = true; }
        @Override void reject(String msg, String code) { refused = msg; done = true; }
    }
    static TCall call(String method, Object... kv) {
        Json d = new Json();
        for (int i = 0; i < kv.length; i += 2) d.put((String) kv[i], kv[i + 1]);
        return new TCall(method, d);
    }

    /** What the page was told (a SoranixNative event), and what was asked of the user. */
    static final class Event { final String name; final Json data; Event(String n, Json d) { name = n; data = d; } }
    static final class Ask { final String alias; final Call call; final Runnable then; Ask(String a, Call c, Runnable t) { alias = a; call = c; then = t; } }
    final List<Event> events = new java.util.concurrent.CopyOnWriteArrayList<>();
    final List<Ask> asks = new ArrayList<>();
    final Set<String> granted = new HashSet<>();

    AppCompatActivity activity;
    FrameLayout parent;
    WebView main;
    NativeApi api;

    @Before public void setUp() {
        activity = Robolectric.buildActivity(AppCompatActivity.class).create().get();
        activity.setTheme(androidx.appcompat.R.style.Theme_AppCompat);
        parent = new FrameLayout(activity);
        main = new WebView(activity);
        parent.addView(main);
        activity.setContentView(parent);
        api = new NativeApi(new NativeApi.Env() {
            @Override public android.content.Context context() { return activity; }
            @Override public FrameLayout screen() { return parent; }
            @Override public void emit(String event, JSONObject data) { events.add(new Event(event, Json.from(data))); }
            @Override public void onUi(Runnable r) { activity.runOnUiThread(r); }
            @Override public boolean granted(String alias) { return granted.contains(alias); }
            @Override public void askPermission(String alias, Call call, Runnable then) { asks.add(new Ask(alias, call, then)); }
        });
    }
    void grant(String alias) { granted.add(alias); }
    void idle() { shadowOf(Looper.getMainLooper()).idle(); }

    // ---------------------------------------------------------------- Blowfish (Pandora)

    @Test public void blowfishBothWays() throws Exception {
        TCall enc = call("blowfish", "hex", "0001020304050607", "key", "R=U!LH$O2B#", "encrypt", true);
        api.blowfish(enc);
        Cipher c = Cipher.getInstance("Blowfish/ECB/NoPadding");
        c.init(Cipher.ENCRYPT_MODE, new SecretKeySpec("R=U!LH$O2B#".getBytes("UTF-8"), "Blowfish"));
        StringBuilder want = new StringBuilder();
        for (byte b : c.doFinal(new byte[]{ 0, 1, 2, 3, 4, 5, 6, 7 })) want.append(String.format("%02x", b));
        assertEquals(want.toString(), enc.answer.getString("hex"));
        TCall dec = call("blowfish", "hex", enc.answer.getString("hex"), "key", "R=U!LH$O2B#", "encrypt", false);
        api.blowfish(dec);
        assertEquals("0001020304050607", dec.answer.getString("hex"));
    }

    @Test public void blowfishOnlyWholeBlocks() {
        TCall c = call("blowfish", "hex", "000102", "key", "k", "encrypt", true);
        api.blowfish(c);
        assertEquals("Blowfish needs whole 8-byte blocks", c.refused);
    }

    // ---------------------------------------------------------------- the relay

    @Test public void theRelaysAddressHasItsSecret() {
        TCall c = call("relay");
        api.relay(c);
        assertTrue(c.answer.getString("base"), c.answer.getString("base").matches("http://127\\.0\\.0\\.1:\\d+/" + AudioRelay.SECRET + "/a\\?u="));
    }

    @Test public void aServerThePlayerHasLinksToMayBeRelayed() {
        api.relayAllow(call("relayAllow", "host", "Music.Home.Lan:4533"));
        assertTrue(AudioRelay.extraHosts.contains("music.home.lan:4533"));
        int before = AudioRelay.extraHosts.size();
        TCall empty = call("relayAllow", "host", "");
        api.relayAllow(empty);
        assertEquals(before, AudioRelay.extraHosts.size());
        assertTrue(empty.done);
    }

    // ---------------------------------------------------------------- the phone's browser

    @Test public void aPageInThePhonesBrowser() {
        TCall c = call("openUrl", "url", "https://plex.tv/link");
        api.openUrl(c);
        Intent i = shadowOf(activity).getNextStartedActivity();
        assertEquals(Intent.ACTION_VIEW, i.getAction());
        assertEquals("https://plex.tv/link", i.getDataString());
        assertTrue(c.done);
    }

    @Test public void onlyWebAddressesInTheBrowser() {
        for (String u : new String[]{ "javascript:alert(1)", "file:///data/data/x", "intent://x#Intent;end", "" }) {
            TCall c = call("openUrl", "url", u);
            api.openUrl(c);
            assertEquals(u, "not a web address", c.refused);
        }
        assertNull(shadowOf(activity).getNextStartedActivity());
    }

    // ---------------------------------------------------------------- cookies (sign-ins)

    @Test public void cookiesSetReadAndAskedFor() {
        TCall set = call("setCookie", "url", "https://soundcloud.com", "value", "oauth_token=abc; Path=/");
        api.setCookie(set);
        idle();
        TCall get = call("getCookies", "url", "https://soundcloud.com");
        api.getCookies(get);
        assertTrue(get.answer.getString("cookie"), get.answer.getString("cookie").contains("oauth_token=abc"));
        TCall has = call("hasCookie", "url", "https://soundcloud.com", "cookie", "oauth_token");
        api.hasCookie(has);
        assertTrue(has.answer.getBool("has"));
        TCall none = call("getCookies", "url", "https://nothing.test");
        api.getCookies(none);
        assertEquals("", none.answer.getString("cookie"));
    }

    @Test public void signingOutOfSites() throws Exception {
        Json d = new Json();
        d.put("urls", new org.json.JSONArray(java.util.Arrays.asList("https://open.spotify.com", "https://accounts.spotify.com")));
        TCall c = new TCall("clearCookies", d);
        api.clearCookies(c);
        assertTrue(c.done);
        assertNull(c.refused);
        TCall bad = call("clearCookies");
        api.clearCookies(bad);
        assertNotNull("no list of addresses", bad.refused);
    }

    // ---------------------------------------------------------------- what plays (the lock screen)

    @Test public void theSongToTheLockScreenAndNothingAfter() {
        PlaybackService.session = null; PlaybackService.instance = null;
        TCall c = call("nowPlaying", "title", "Feeling Good", "artist", "Nina Simone", "album", "X", "art", "", "playing", true, "pos", 1000, "dur", 177000);
        api.nowPlaying(c);
        assertTrue(c.done);
        assertNotNull(shadowOf(activity.getApplication()).getNextStartedService());
        TCall clear = call("nowPlaying", "title", "");
        api.nowPlaying(clear);
        assertTrue(clear.done);
    }

    @Test public void theMetersGain() {
        TCall c = call("meterGain", "db", -9.5);
        api.meterGain(c);
        assertEquals(-9.5, OutputMeter.GAIN_DB, 0);
        OutputMeter.GAIN_DB = -15;
    }

    // ---------------------------------------------------------------- kept secrets (the keystore)

    @Test public void nothingKeptReadsAsNothing() {
        TCall c = call("read", "name", "file:navidrome.json");
        api.read(c);
        assertFalse(c.answer.has("value"));
    }

    @Test public void somethingUnreadableReadsAsNothing() {
        activity.getSharedPreferences("soranix-secure", 0).edit().putString("file:x.json", "not:sealed").commit();
        TCall c = call("read", "name", "file:x.json");
        api.read(c);
        assertTrue(c.done);
        assertFalse("(the key changed, or the data is damaged: as if nothing was kept)", c.answer.has("value"));
    }

    @Test public void forgotten() {
        TCall c = call("forget", "name", "file:x.json");
        api.forget(c);
        assertTrue(c.done);
    }

    // ---------------------------------------------------------------- waiting for a thread's answer
    static void waitFor(TCall c) throws Exception {
        for (int i = 0; i < 200 && !c.done; i++) Thread.sleep(25);
        assertTrue(c.method + " answered", c.done);
    }
    // ---------------------------------------------------------------- the phone's music (permission given)

    @Test public void thePhonesMusicWithTheRelaysAddress() throws Exception {
        PhoneMusicTest.Media.songs.clear();
        PhoneMusicTest.Media.songs.add(PhoneMusicTest.song(41, "Feeling Good", "Nina Simone", "X", 0, 1000, 1, 1965, "/storage/emulated/0/Music/a.mp3", "audio/mpeg", 0));
        Robolectric.setupContentProvider(PhoneMusicTest.Media.class, MediaStore.AUTHORITY);
        TCall c = call("phoneMusic");
        grant("music"); api.phoneMusic(c);
        waitFor(c);
        assertNull(c.refused);
        assertEquals("Feeling Good", c.answer.getJSONArray("tracks").getJSONObject(0).getString("title"));
        assertEquals("the relay serves the songs (and its secret)", AudioRelay.base(), c.answer.getString("base"));
    }

    @Test public void thePhonesMusicRefusedSaysWhereToAllowIt() throws Exception {
        TCall c = call("phoneMusic");
        api.phoneMusic(c);
        assertEquals("not allowed yet: the user is asked", 1, asks.size());
        assertEquals("music", asks.get(0).alias);
        asks.get(0).then.run();   // (still not allowed)
        assertTrue(c.refused, c.refused.contains("Android settings > Apps > Soranix > Permissions"));
    }

    // ---------------------------------------------------------------- Spotify Premium's meter and equalizer

    @Test public void theMeterAllowedButAndroidsVisualizerFailingSaysWhy() {
        TCall c = call("meterStart");
        grant("microphone"); api.meterStart(c);
        assertFalse(c.answer.getBool("on"));
        assertNotNull("why, for the page's log", c.answer.getString("why"));
        TCall stop = call("meterStop");
        api.meterStop(stop);
        assertTrue(stop.done);
    }

    @Test public void theMeterRefusedIsRememberedAsDenied() throws Exception {
        TCall c = call("meterStart");
        api.meterStart(c);
        assertEquals("microphone", asks.get(0).alias);
        asks.get(0).then.run();   // (still not allowed)
        assertFalse(c.answer.getBool("on"));
        assertEquals("denied", c.answer.getString("why"));
    }

    @Test public void theEqualizerOffAndOn() throws Exception {
        TCall off = call("outputEq", "on", false, "pre", 0, "bands", new org.json.JSONArray(java.util.Arrays.asList(1.0, 2.0, 3.0)));
        api.outputEq(off);
        assertEquals("off", off.answer.getString("bands"));
        TCall on = call("outputEq", "on", true, "pre", 2, "bands", new org.json.JSONArray(java.util.Arrays.asList(1.0, 2.0)));
        api.outputEq(on);
        // (Android's own equalizer isn't there in these tests: the page is told why)
        assertTrue(on.done);
        if (on.refused != null) assertTrue(on.refused, on.refused.startsWith("Equalizer: "));
    }

    // ---------------------------------------------------------------- kept secrets, the song on air

    @Test public void aSecretThatCantBeLockedSaysSo() {
        TCall c = call("keep", "name", "file:navidrome.json", "value", "{}");
        api.keep(c);
        // (no Android keystore in these tests: on a phone it locks it)
        assertTrue(c.done);
        if (c.refused != null) assertTrue(c.refused, c.refused.startsWith("Could not lock it"));
    }

    @Test public void theSongOnAirOfAStationThatIsntThere() throws Exception {
        TCall c = call("icyTitle", "url", "http://127.0.0.1:1/nothing");
        api.icyTitle(c);
        waitFor(c);
        assertEquals("", c.answer.getString("title"));
    }

    // ---------------------------------------------------------------- events for the page

    /** What the page is told of one event, in order. */
    final class Heard {
        final String event;
        Heard(String event) { this.event = event; }
        List<Json> answers() { List<Json> r = new ArrayList<>(); for (Event e : events) if (e.name.equals(event)) r.add(e.data); return r; }
    }
    Heard listen(String event) { return new Heard(event); }

    @Test public void theLockScreensButtonsReachThePage() throws Exception {
        Heard l = listen("media");
        PlaybackService.listener.onAction("seekto", 61500);
        assertEquals("seekto", l.answers().get(0).getString("action"));
        assertEquals(61500, (long) l.answers().get(0).getLong("seekMs"));
    }

    @Test public void theHiddenPagesNewsReachesThePage() throws Exception {
        Heard nav = listen("hiddenNav"), audio = listen("hiddenAudio");
        api.hiddenOpen(call("hiddenOpen", "name", "ytm", "url", "https://music.youtube.com/", "ua", "", "start", ""));
        idle();
        WebView w = hiddenView();
        shadowOf(w).getWebViewClient().onPageFinished(w, "https://music.youtube.com/");
        Json e = nav.answers().get(nav.answers().size() - 1);
        assertEquals("ytm", e.getString("name"));
        assertTrue(e.getBool("loaded"));
        Object bridge = shadowOf(w).getJavascriptInterface("SxHidden");
        bridge.getClass().getMethod("audio", String.class).invoke(bridge, "AAEC");
        assertEquals("AAEC", audio.answers().get(0).getString("data"));
    }

    // ---------------------------------------------------------------- the hidden pages

    WebView hiddenView() { return api.hiddenPages().get("ytm"); }

    @Test public void aHiddenPageOpenedRunAndClosed() throws Exception {
        TCall open = call("hiddenOpen", "name", "ytm", "url", "https://music.youtube.com/", "ua", "", "start", "");
        api.hiddenOpen(open);
        idle();
        assertTrue(open.done);
        WebView w = hiddenView();
        assertNotNull(w);

        TCall run = call("hiddenRun", "name", "ytm", "js", "1 + 1");
        api.hiddenRun(run);
        idle();
        assertFalse("waits for the page's answer", run.done);
        Matcher m = Pattern.compile("SxHidden\\.done\\(\"([^\"]+)\"").matcher(shadowOf(w).getLastEvaluatedJavascript());
        assertTrue(m.find());
        Object bridge = shadowOf(w).getJavascriptInterface("SxHidden");
        bridge.getClass().getMethod("done", String.class, String.class).invoke(bridge, m.group(1), "{\"v\":2}");
        assertEquals("{\"v\":2}", run.answer.getString("json"));

        TCall exec = call("hiddenExec", "name", "ytm", "code", "window.x = 1");
        api.hiddenExec(exec); idle();
        assertTrue(exec.done);
        TCall show = call("hiddenShow", "name", "ytm", "on", true);
        api.hiddenShow(show); idle();
        assertTrue(show.done);
        TCall ua = call("hiddenUa", "name", "ytm", "ua", "X");
        api.hiddenUa(ua); idle();
        TCall load = call("hiddenLoad", "name", "ytm", "url", "https://music.youtube.com/x");
        api.hiddenLoad(load); idle();
        TCall url = call("hiddenUrl", "name", "ytm");
        api.hiddenUrl(url); idle();
        assertEquals("https://music.youtube.com/x", url.answer.getString("url"));
        TCall close = call("hiddenClose", "name", "ytm");
        api.hiddenClose(close); idle();
        assertTrue(close.done);
        assertNull(hiddenView());
    }

    @Test public void aPageThatIsntOpen() {
        TCall run = call("hiddenRun", "name", "nothing", "js", "1");
        api.hiddenRun(run); idle();
        assertEquals("that page isn't open", run.refused);
        TCall exec = call("hiddenExec", "name", "nothing", "code", "1");
        api.hiddenExec(exec); idle();
        assertEquals("that page isn't open", exec.refused);
    }

    @Test public void thePageStartingAgainClosesTheHiddenOnes() {
        api.hiddenOpen(call("hiddenOpen", "name", "ytm", "url", "https://music.youtube.com/", "ua", "", "start", ""));
        idle();
        assertNotNull(hiddenView());
        NativeApi.resetHidden();
        assertNull(hiddenView());
    }

    // ---------------------------------------------------------------- the page's call, by name

    @Test public void aCallIsRunByItsName() {
        TCall c = call("blowfish", "hex", "0001020304050607", "key", "k", "encrypt", true);
        api.handle("blowfish", c);
        assertNotNull(c.answer);
        assertEquals(16, c.answer.getString("hex").length());
    }

    @Test public void aNameThatIsNotAMethodIsRefused() {
        TCall c = call("rm");
        api.handle("rm", c);
        assertTrue(c.refused, c.refused.contains("no method rm"));
        TCall hidden = call("meterGo");   // (a private helper is not the page's to call)
        api.handle("meterGo", hidden);
        assertTrue(hidden.refused.contains("no method"));
    }

    @Test public void aMethodThatThrowsRefusesTheCall() {
        TCall c = new TCall("relayAllow", null) { @Override String getString(String key, String fallback) { throw new IllegalStateException("broken"); } };
        api.handle("relayAllow", c);
        assertEquals("broken", c.refused);
    }

    @Test public void theMethodsThePageMayCallAreTheKnownOnes() {
        assertEquals(new java.util.TreeSet<>(java.util.Arrays.asList(
                "blowfish", "clearCookies", "forget", "getCookies", "hasCookie", "hiddenClose", "hiddenExec", "hiddenLoad", "hiddenOpen",
                "hiddenRun", "hiddenShow", "hiddenUa", "hiddenUrl", "icyTitle", "keep", "meterGain", "meterStart", "meterStop", "nowPlaying",
                "openUrl", "outputEq", "phoneMusic", "read", "relay", "relayAllow", "setCookie")), new java.util.TreeSet<>(NativeApi.methods()));
    }
}
