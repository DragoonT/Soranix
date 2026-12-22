package com.soranix.mobile;

import android.annotation.SuppressLint;
import android.content.Context;
import android.content.Intent;
import android.content.MutableContextWrapper;
import android.net.Uri;
import android.os.Handler;
import android.os.Looper;
import android.util.Log;
import android.view.ViewGroup;
import android.webkit.ConsoleMessage;
import android.webkit.PermissionRequest;
import android.webkit.ValueCallback;
import android.webkit.WebChromeClient;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.widget.FrameLayout;

import androidx.core.content.ContextCompat;
import androidx.webkit.WebViewAssetLoader;
import androidx.webkit.WebViewCompat;
import androidx.webkit.WebViewFeature;

import org.json.JSONObject;

import java.io.ByteArrayOutputStream;
import java.io.InputStream;
import java.util.Collections;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/**
 * The player page, and everything round it, owned by the app and not by a screen: the page is
 * made when the app's process starts (by the screen, or by the playback service when a media button
 * or the car needs it with no screen open), and the screen only borrows it (attach / detach).
 * So a media button or the car finds the page there with the process alive, whether or not the
 * app is on the screen.
 *
 * It holds the page's web view, its two-way line to Android (PageBridge: what Capacitor's bridge
 * was), the app's native calls (NativeApi), and the web requests (NativeHttp). One per process.
 */
final class PageHost {
    private static PageHost instance;

    /** The host of this process (made on first use: call it on the main thread). */
    static synchronized PageHost get(Context context) {
        if (instance == null) instance = new PageHost(context.getApplicationContext());
        return instance;
    }

    /** The host if it exists already. */
    static synchronized PageHost peek() { return instance; }

    /** For the tests: a host with nothing left of an earlier one. */
    static synchronized void forgetForTests() { if (instance != null) instance.destroy(); instance = null; }

    /** What the open screen does for the page: it holds the page's layout, and does what needs a window. */
    interface Screen {
        FrameLayout root();
        android.app.Activity activity();
        /** The app goes to the background (the page's Back at its last window). */
        void minimize();
        /** Asks for a permission (Android's dialog); then runs `done`, whatever the answer. */
        void requestPermission(String permission, Runnable done);
        /** A file for the page's file picker; false: no screen to pick on. */
        boolean chooseFile(ValueCallback<Uri[]> result, WebChromeClient.FileChooserParams params);
    }

    private static final String TAG = "Soranix";
    private final Context app;
    private final Handler ui = new Handler(Looper.getMainLooper());
    private final ExecutorService network = Executors.newCachedThreadPool();
    private final PageRetry retry = new PageRetry();
    final PageBridge bridge;
    final NativeApi api;
    private MutableContextWrapper context;
    private WebView page;
    private volatile Screen screen;
    private String bridgeScript;

    private PageHost(Context app) {
        this.app = app;
        this.bridge = new PageBridge(js -> ui.post(() -> { if (page != null) page.evaluateJavascript(js, null); }), this::handle);
        this.api = new NativeApi(new NativeApi.Env() {
            @Override public Context context() { return PageHost.this.app; }
            @Override public FrameLayout screen() { Screen s = screen; return s == null ? null : s.root(); }
            @Override public void emit(String event, JSONObject data) {
                // (a button pressed while the page is still loading waits for it; the rest is only told to a page that listens)
                if (event.equals("media")) bridge.emitOrKeep("SoranixNative", event, data);
                else bridge.emit("SoranixNative", event, data);
            }
            @Override public void onUi(Runnable r) { ui.post(r); }
            @Override public boolean granted(String alias) {
                return ContextCompat.checkSelfPermission(PageHost.this.app, permissionOf(alias)) == android.content.pm.PackageManager.PERMISSION_GRANTED;
            }
            @Override public void askPermission(String alias, Call call, Runnable then) {
                Screen s = screen;
                if (s == null) { then.run(); return; }   // (no window to ask on: the call looks again, and says it isn't allowed)
                ui.post(() -> s.requestPermission(permissionOf(alias), then));
            }
        });
        make();
    }

    static String permissionOf(String alias) {
        switch (alias) {
            case "microphone": return android.Manifest.permission.RECORD_AUDIO;
            case "music": return android.Manifest.permission.READ_MEDIA_AUDIO;
            default: return android.Manifest.permission.READ_EXTERNAL_STORAGE;
        }
    }

    /** The player page's web view (null once destroyed). */
    WebView page() { return page; }

    /** The open screen, or null. */
    Screen screen() { return screen; }

    // ---------------------------------------------------------------- the page

    @SuppressLint({"SetJavaScriptEnabled", "JavascriptInterface"})
    private void make() {
        WebView.setWebContentsDebuggingEnabled((app.getApplicationInfo().flags & android.content.pm.ApplicationInfo.FLAG_DEBUGGABLE) != 0);
        context = new MutableContextWrapper(app);   // (the screen's while it shows the page: dialogs and the keyboard need it)
        page = new WebView(context);
        WebSettings s = page.getSettings();
        s.setJavaScriptEnabled(true);
        s.setDomStorageEnabled(true);
        s.setMediaPlaybackRequiresUserGesture(false);
        s.setJavaScriptCanOpenWindowsAutomatically(true);   // (window.open: the client sends it to the browser)
        s.setAllowFileAccess(false);

        WebViewAssetLoader files = new WebViewAssetLoader.Builder().setDomain(PlayerPageClient.HOST)
                .addPathHandler("/", path -> new WebViewAssetLoader.AssetsPathHandler(app).handle("public/" + path)).build();
        page.setWebViewClient(new PlayerPageClient(files, bridge, retry, () -> ui.post(this::restart), this::openOutside));
        page.setWebChromeClient(new WebChromeClient() {
            // Spotify's player plays protected (DRM) audio: the web view asks the app first
            @Override public void onPermissionRequest(PermissionRequest request) {
                if (!PlayerPageClient.grantsProtectedMedia(request)) request.deny();
            }
            // (the page's console to logcat, under the name it has always had there: android.js says to look for it)
            @Override public boolean onConsoleMessage(ConsoleMessage m) {
                int priority = m.messageLevel() == ConsoleMessage.MessageLevel.ERROR ? Log.ERROR
                        : m.messageLevel() == ConsoleMessage.MessageLevel.WARNING ? Log.WARN : Log.DEBUG;
                Log.println(priority, "Capacitor/Console", m.message() + " -- From line " + m.lineNumber() + " of " + m.sourceId());
                return true;
            }
            @Override public boolean onShowFileChooser(WebView view, ValueCallback<Uri[]> result, FileChooserParams params) {
                Screen sc = screen;
                if (sc == null || !sc.chooseFile(result, params)) { result.onReceiveValue(null); }
                return true;
            }
        });
        page.addJavascriptInterface(bridge, "SxBridge");
        if (WebViewFeature.isFeatureSupported(WebViewFeature.DOCUMENT_START_SCRIPT))
            WebViewCompat.addDocumentStartJavaScript(page, bridgeScript(), Collections.singleton("https://" + PlayerPageClient.HOST));
        else Log.e(TAG, "this Android System WebView can't add a script before the page's own: the player page can't reach Android");
        page.loadUrl(PlayerPageClient.PAGE);
    }

    /** host-bridge.js, as packed into the app. */
    private String bridgeScript() {
        if (bridgeScript != null) return bridgeScript;
        try (InputStream in = app.getAssets().open("public/host-bridge.js")) {
            ByteArrayOutputStream o = new ByteArrayOutputStream();
            byte[] b = new byte[8192]; int n;
            while ((n = in.read(b)) > 0) o.write(b, 0, n);
            return bridgeScript = o.toString("UTF-8");
        } catch (Exception e) {
            Log.e(TAG, "host-bridge.js is not in the app: " + e);
            return bridgeScript = "";
        }
    }

    private void openOutside(Uri uri) {
        try {
            Intent i = new Intent(Intent.ACTION_VIEW, uri).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
            app.startActivity(i);
        } catch (Exception e) { Log.w(TAG, "no app opens " + uri + ": " + e); }
    }

    /** The player page made again (its process was stopped by Android, or it came to nothing): the hidden pages go too. */
    void restart() {
        Log.i(TAG, "the player page starts again");
        NativeApi.resetHidden();
        bridge.reset();
        WebView old = page;
        ViewGroup parent = old == null ? null : (ViewGroup) old.getParent();
        if (parent != null) parent.removeView(old);
        if (old != null) old.destroy();
        make();
        Screen s = screen;
        if (s != null) put(s);
    }

    private void destroy() {
        NativeApi.resetHidden();
        if (page != null) { ViewGroup p = (ViewGroup) page.getParent(); if (p != null) p.removeView(page); page.destroy(); page = null; }
        network.shutdownNow();
    }

    // ---------------------------------------------------------------- a screen borrowing the page

    /** The screen shows the page (main thread). */
    void attach(Screen s) {
        screen = s;
        put(s);
    }

    private void put(Screen s) {
        if (page == null) return;
        context.setBaseContext(s.activity());
        if (page.getParent() != null) ((ViewGroup) page.getParent()).removeView(page);
        s.root().addView(page, new FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
    }

    /** The screen lets the page go (it is closing or turning): the page goes on running. Does nothing if another screen has it by now. */
    void detach(Screen s) {
        if (screen != s) return;
        screen = null;
        if (page != null) {
            if (page.getParent() != null) ((ViewGroup) page.getParent()).removeView(page);
            context.setBaseContext(app);
        }
        if (api != null) api.hiddenPagesOffScreen();
    }

    // ---------------------------------------------------------------- what the page asks of Android

    private void handle(String plugin, String method, JSONObject args, PageBridge.Reply reply) {
        switch (plugin) {
            case "SoranixNative": api.handle(method, new Call(args, reply)); return;
            case "CapacitorHttp": http(method, args, reply); return;
            case "App":
                if (method.equals("minimizeApp")) {
                    Screen s = screen;
                    if (s != null) ui.post(s::minimize);
                    reply.resolve(new JSONObject());
                } else reply.reject("App has no method " + method, "UnknownMethod");
                return;
            default: reply.reject("there is no plugin " + plugin, "UnknownPlugin");
        }
    }

    private void http(String method, JSONObject args, PageBridge.Reply reply) {
        final JSONObject a;
        try {
            a = new JSONObject(args.toString());
            if (!method.equals("request")) {
                if (!method.matches("get|post|put|patch|delete")) { reply.reject("CapacitorHttp has no method " + method, "UnknownMethod"); return; }
                a.put("method", method.toUpperCase(java.util.Locale.ROOT));
            }
        } catch (org.json.JSONException e) { reply.reject(String.valueOf(e.getMessage()), "JSONException"); return; }
        network.execute(() -> {
            // (no user agent of our own: Capacitor's was empty too, so the requests went out as Java's own, "Dalvik/...", and not
            //  as the web view's Chrome: Pandora's API answers a browser's name with a refusal)
            try { reply.resolve(NativeHttp.request(a, null)); }
            catch (Exception e) { reply.reject(e.getLocalizedMessage() == null ? e.getClass().getSimpleName() : e.getLocalizedMessage(), e.getClass().getSimpleName()); }
        });
    }
}
