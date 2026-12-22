package com.soranix.mobile;

import android.content.Context;
import org.json.JSONArray;
import org.json.JSONObject;
import android.content.SharedPreferences;
import android.os.Build;
import android.security.keystore.KeyGenParameterSpec;
import android.security.keystore.KeyProperties;
import android.util.Base64;

import java.nio.charset.StandardCharsets;
import java.security.KeyStore;

import javax.crypto.Cipher;
import javax.crypto.KeyGenerator;
import javax.crypto.SecretKey;
import javax.crypto.spec.GCMParameterSpec;
import javax.crypto.spec.SecretKeySpec;

/**
 * Soranix's own Android pieces that the page can't do itself:
 * - blowfish: Blowfish ECB over whole 8-byte blocks (Pandora's requests and its clock);
 * - keep / read / forget: a small secret (your Pandora login), locked with a key that lives in
 *   Android's keystore (it never leaves the phone's secure hardware), kept in this app's
 *   private settings.
 */
final class NativeApi {
    /** What this needs of the app around it (the page host, or Capacitor while it is still there). */
    interface Env {
        Context context();
        /** The open screen's layout, or null: a hidden page to sign in is put on it. */
        android.widget.FrameLayout screen();
        /** Something Android tells the page (a SoranixNative event). */
        void emit(String event, JSONObject data);
        void onUi(Runnable r);
        /** Whether a permission (microphone, music, storage) is granted. */
        boolean granted(String alias);
        /** Asks for it (needs the screen); then runs `then` whatever the answer (it looks again). */
        void askPermission(String alias, Call call, Runnable then);
    }

    private final Env env;

    NativeApi(Env env) {
        this.env = env;
        instance = this;
        AudioRelay.ctx = env.context().getApplicationContext();
        // the lock screen's, the notification's, headphone and Bluetooth buttons: to the page
        PlaybackService.listener = (action, ms) -> {
            Json e = new Json();
            e.put("action", action);
            e.put("seekMs", ms);
            env.emit("media", e);
        };
    }

    private static final java.util.Map<String, java.lang.reflect.Method> METHODS = new java.util.HashMap<>();
    static {
        for (java.lang.reflect.Method m : NativeApi.class.getDeclaredMethods())
            if (m.isAnnotationPresent(NativeMethod.class)) METHODS.put(m.getName(), m);
    }
    /** The names the page may call. */
    static java.util.Set<String> methods() { return java.util.Collections.unmodifiableSet(METHODS.keySet()); }

    /** The page's call: the method of that name, or a refusal. */
    void handle(String method, Call call) {
        java.lang.reflect.Method m = METHODS.get(method);
        if (m == null) { call.reject("SoranixNative has no method " + method, "UnknownMethod"); return; }
        try { m.invoke(this, call); }
        catch (java.lang.reflect.InvocationTargetException e) { Throwable t = e.getCause() == null ? e : e.getCause(); call.reject(String.valueOf(t.getMessage()), t.getClass().getSimpleName()); }
        catch (IllegalAccessException e) { call.reject(String.valueOf(e.getMessage()), "IllegalAccess"); }
    }

    // ---- hidden web pages (HiddenWebs): Spotify's web player and YouTube Music
    private HiddenWebs hidden;
    private static NativeApi instance;
    /** The page is starting again (its process was stopped): the hidden pages go too. */
    static void resetHidden() {
        NativeApi me = instance;
        if (me != null && me.hidden != null) { me.hidden.closeAll(); me.hidden = null; }
    }
    private final java.util.Map<String, Call> waiting = new java.util.concurrent.ConcurrentHashMap<>();

    /** (for the tests) */
    HiddenWebs hiddenPages() { return hidden(); }

    /** The screen is going: a hidden page on it goes back to running unseen. */
    void hiddenPagesOffScreen() { if (hidden != null) hidden.takeOffScreen(); }

    private HiddenWebs hidden() {
        if (hidden == null) hidden = new HiddenWebs(env.context(), env::screen, new HiddenWebs.Events() {
            @Override public void nav(String name, String url, boolean loaded) {
                Json e = new Json(); e.put("name", name); e.put("url", url); e.put("loaded", loaded);
                env.emit("hiddenNav", e);
            }
            @Override public void audio(String name, String data) {
                Json e = new Json(); e.put("name", name); e.put("data", data);
                env.emit("hiddenAudio", e);
            }
            @Override public void answer(String id, String json) {
                Call c = waiting.remove(id);
                if (c == null) return;
                Json r = new Json(); r.put("json", json); c.resolve(r);
            }
        });
        return hidden;
    }
    private void onUi(Call call, Runnable r) {
        env.onUi(() -> { try { r.run(); } catch (Exception e) { call.reject(String.valueOf(e.getMessage())); } });
    }

    @NativeMethod
    public void hiddenOpen(Call call) {
        onUi(call, () -> {
            hidden().open(call.getString("name", ""), call.getString("url", ""), call.getString("ua", ""), call.getString("start", ""));
            call.resolve();
        });
    }
    @NativeMethod
    public void hiddenUa(Call call) { onUi(call, () -> { hidden().userAgent(call.getString("name", ""), call.getString("ua", "")); call.resolve(); }); }
    @NativeMethod
    public void hiddenLoad(Call call) { onUi(call, () -> { hidden().load(call.getString("name", ""), call.getString("url", "")); call.resolve(); }); }
    @NativeMethod
    public void hiddenShow(Call call) {
        onUi(call, () -> { hidden().show(call.getString("name", ""), Boolean.TRUE.equals(call.getBoolean("on", true))); call.resolve(); });
    }
    @NativeMethod
    public void hiddenClose(Call call) { onUi(call, () -> { hidden().close(call.getString("name", "")); call.resolve(); }); }
    @NativeMethod
    public void hiddenUrl(Call call) {
        onUi(call, () -> { Json r = new Json(); r.put("url", hidden().url(call.getString("name", ""))); call.resolve(r); });
    }
    /** Runs an expression in a hidden page; resolves with { json } when it answers ({ v } or { e }). */
    @NativeMethod
    public void hiddenRun(Call call) {
        onUi(call, () -> {
            String id = hidden().run(call.getString("name", ""), call.getString("js", "undefined"));
            if (id == null) { call.reject("that page isn't open"); return; }
            waiting.put(id, call);
        });
    }
    /** Runs a script (the YouTube Music bridge) in a hidden page as it is. */
    @NativeMethod
    public void hiddenExec(Call call) {
        onUi(call, () -> {
            if (!hidden().exec(call.getString("name", ""), call.getString("code", ""))) { call.reject("that page isn't open"); return; }
            call.resolve();
        });
    }
    @NativeMethod
    public void hasCookie(Call call) {
        Json r = new Json(); r.put("has", HiddenWebs.hasCookie(call.getString("url", ""), call.getString("cookie", ""))); call.resolve(r);
    }
    /** The cookies the phone keeps for an address, as "a=1; b=2" (the SoundCloud login among them). */
    @NativeMethod
    public void getCookies(Call call) {
        String c = android.webkit.CookieManager.getInstance().getCookie(call.getString("url", ""));
        Json r = new Json(); r.put("cookie", c == null ? "" : c); call.resolve(r);
    }
    /** Sets one cookie ("name=value; Domain=...; Path=/; Secure; ...") for an address. */
    @NativeMethod
    public void setCookie(Call call) {
        android.webkit.CookieManager cm = android.webkit.CookieManager.getInstance();
        cm.setCookie(call.getString("url", ""), call.getString("value", ""), ok -> { cm.flush(); call.resolve(); });
    }
    @NativeMethod
    public void clearCookies(Call call) {
        try {
            JSONArray a = call.getArray("urls");
            String[] urls = new String[a.length()];
            for (int i = 0; i < urls.length; i++) urls[i] = a.getString(i);
            HiddenWebs.clearCookies(urls);
            call.resolve();
        } catch (Exception e) { call.reject(String.valueOf(e.getMessage())); }
    }

    // ---- the phone's sound output, measured (OutputMeter): Spotify Premium's visualizers
    private final OutputMeter meter = new OutputMeter();

    /** Starts measuring (asks for the microphone permission first, once); resolves { on }. */
    @NativeMethod
    public void meterStart(Call call) {
        if (!env.granted("microphone")) { env.askPermission("microphone", call, () -> meterAllowed(call)); return; }
        meterGo(call);
    }
    private void meterAllowed(Call call) {
        if (!env.granted("microphone")) { Json r = new Json(); r.put("on", false); r.put("why", "denied"); call.resolve(r); return; }
        meterGo(call);
    }
    private void meterGo(Call call) {
        try {
            meter.start(data -> { Json e = new Json(); e.put("name", "device"); e.put("data", data); env.emit("hiddenAudio", e); });
            Json r = new Json(); r.put("on", true); call.resolve(r);
        } catch (Exception e) { Json r = new Json(); r.put("on", false); r.put("why", String.valueOf(e.getMessage())); call.resolve(r); }
    }
    @NativeMethod
    public void meterStop(Call call) { meter.stop(); call.resolve(); }

    // ---- Android's equalizer on the phone's output (OutputEq): Spotify Premium's equalizer
    private final OutputEq outEq = new OutputEq();
    @NativeMethod
    public void outputEq(Call call) {
        try {
            double[] g = new double[10];
            JSONArray a = call.getArray("bands");
            for (int i = 0; i < 10; i++) g[i] = a != null && i < a.length() ? a.getDouble(i) : 0;
            String r = outEq.set(Boolean.TRUE.equals(call.getBoolean("on", false)), call.getDouble("pre", 0.0), g);
            Json o = new Json(); o.put("bands", r); call.resolve(o);
        } catch (Exception e) { call.reject("Equalizer: " + e.getMessage()); }
    }
    @NativeMethod
    public void meterGain(Call call) { OutputMeter.GAIN_DB = call.getDouble("db", 0.0); call.resolve(); }

    // ---- the phone's own music (PhoneMusic), for the Local player
    private String musicAlias() { return Build.VERSION.SDK_INT >= 33 ? "music" : "storage"; }
    /** The phone's music library (asks for the music permission first, once). */
    @NativeMethod
    public void phoneMusic(Call call) {
        if (!env.granted(musicAlias())) { env.askPermission(musicAlias(), call, () -> phoneMusicAllowed(call)); return; }
        phoneMusicGo(call);
    }
    private void phoneMusicAllowed(Call call) {
        if (!env.granted(musicAlias())) { call.reject("Soranix may not read the phone's music (Android settings > Apps > Soranix > Permissions)."); return; }
        phoneMusicGo(call);
    }
    private void phoneMusicGo(Call call) {
        new Thread(() -> {
            try {
                AudioRelay.ctx = env.context().getApplicationContext();
                Json r = Json.from(PhoneMusic.list(env.context()));
                r.put("base", AudioRelay.base());
                call.resolve(r);
            } catch (Exception e) { call.reject("Could not read the phone's music: " + e.getMessage()); }
        }, "phone-music").start();
    }

    /** The song playing now (or paused), for the lock screen and the notification. */
    @NativeMethod
    public void nowPlaying(Call call) {
        if (call.getString("title", "").isEmpty()) { PlaybackService.clear(env.context()); call.resolve(); return; }
        PlaybackService.update(env.context(), call.getString("title", ""), call.getString("artist", ""), call.getString("album", ""),
                call.getString("art", ""), Boolean.TRUE.equals(call.getBoolean("playing", false)),
                (long) (double) call.getDouble("pos", 0.0), (long) (double) call.getDouble("dur", 0.0));
        call.resolve();
    }

    private static final String KEY_ALIAS = "soranix-secrets";
    private static final String PREFS = "soranix-secrets";

    private static byte[] fromHex(String h) {
        byte[] b = new byte[h.length() / 2];
        for (int i = 0; i < b.length; i++) b[i] = (byte) Integer.parseInt(h.substring(i * 2, i * 2 + 2), 16);
        return b;
    }

    private static String toHex(byte[] b) {
        StringBuilder s = new StringBuilder(b.length * 2);
        for (byte x : b) s.append(String.format("%02x", x & 0xff));
        return s.toString();
    }

    @NativeMethod
    public void blowfish(Call call) {
        try {
            byte[] data = fromHex(call.getString("hex", ""));
            byte[] key = call.getString("key", "").getBytes(StandardCharsets.UTF_8);
            if (data.length % 8 != 0) { call.reject("Blowfish needs whole 8-byte blocks"); return; }
            Cipher c = Cipher.getInstance("Blowfish/ECB/NoPadding");
            c.init(Boolean.TRUE.equals(call.getBoolean("encrypt", true)) ? Cipher.ENCRYPT_MODE : Cipher.DECRYPT_MODE, new SecretKeySpec(key, "Blowfish"));
            Json r = new Json();
            r.put("hex", toHex(c.doFinal(data)));
            call.resolve(r);
        } catch (Exception e) {
            call.reject("Blowfish failed: " + e.getMessage());
        }
    }

    private SecretKey secretKey() throws Exception {
        KeyStore ks = KeyStore.getInstance("AndroidKeyStore");
        ks.load(null);
        if (ks.containsAlias(KEY_ALIAS)) return ((KeyStore.SecretKeyEntry) ks.getEntry(KEY_ALIAS, null)).getSecretKey();
        KeyGenerator g = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore");
        g.init(new KeyGenParameterSpec.Builder(KEY_ALIAS, KeyProperties.PURPOSE_ENCRYPT | KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256).build());
        return g.generateKey();
    }

    private SharedPreferences prefs() {
        return env.context().getSharedPreferences(PREFS, Context.MODE_PRIVATE);
    }

    @NativeMethod
    public void keep(Call call) {
        try {
            Cipher c = Cipher.getInstance("AES/GCM/NoPadding");
            c.init(Cipher.ENCRYPT_MODE, secretKey());
            byte[] sealed = c.doFinal(call.getString("value", "").getBytes(StandardCharsets.UTF_8));
            String v = Base64.encodeToString(c.getIV(), Base64.NO_WRAP) + ":" + Base64.encodeToString(sealed, Base64.NO_WRAP);
            prefs().edit().putString(call.getString("name", ""), v).apply();
            call.resolve();
        } catch (Exception e) {
            call.reject("Could not lock it: " + e.getMessage());
        }
    }

    @NativeMethod
    public void read(Call call) {
        Json r = new Json();
        try {
            String v = prefs().getString(call.getString("name", ""), null);
            if (v != null) {
                String[] p = v.split(":", 2);
                Cipher c = Cipher.getInstance("AES/GCM/NoPadding");
                c.init(Cipher.DECRYPT_MODE, secretKey(), new GCMParameterSpec(128, Base64.decode(p[0], Base64.NO_WRAP)));
                r.put("value", new String(c.doFinal(Base64.decode(p[1], Base64.NO_WRAP)), StandardCharsets.UTF_8));
            }
        } catch (Exception e) {
            // (the key changed or the data is damaged: as if nothing was kept)
        }
        call.resolve(r);
    }

    /** The audio relay's address on this phone (it starts on first use). */
    @NativeMethod
    public void relay(Call call) {
        try {
            Json r = new Json();
            r.put("base", AudioRelay.base() + "/a?u=");
            call.resolve(r);
        } catch (Exception e) {
            call.reject("Audio relay failed: " + e.getMessage());
        }
    }

    /** The song on air on a radio station, from its stream (IcyTitle): { title }, "" if none. On a
     *  thread of its own: reading the stream takes up to a few seconds. */
    @NativeMethod
    public void icyTitle(Call call) {
        String u = call.getString("url", "");
        new Thread(() -> {
            Json r = new Json();
            try { r.put("title", IcyTitle.read(u, 8000)); }
            catch (Exception e) { r.put("title", ""); }
            call.resolve(r);
        }, "icy-title").start();
    }

    /** A server the player has links to (your Navidrome or Plex server): the relay may fetch from it. */
    @NativeMethod
    public void relayAllow(Call call) {
        String h = call.getString("host", "").toLowerCase(java.util.Locale.ROOT);
        if (!h.isEmpty()) AudioRelay.extraHosts.add(h);
        call.resolve();
    }

    /** A page in the phone's browser (Plex's sign-in, help pages). */
    @NativeMethod
    public void openUrl(Call call) {
        String u = call.getString("url", "");
        if (!u.startsWith("https://") && !u.startsWith("http://")) { call.reject("not a web address"); return; }
        android.content.Intent i = new android.content.Intent(android.content.Intent.ACTION_VIEW, android.net.Uri.parse(u));
        i.addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK);
        env.context().startActivity(i);
        call.resolve();
    }

    @NativeMethod
    public void forget(Call call) {
        prefs().edit().remove(call.getString("name", "")).apply();
        call.resolve();
    }
}
