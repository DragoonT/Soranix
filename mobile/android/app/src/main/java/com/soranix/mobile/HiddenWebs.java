package com.soranix.mobile;

import android.annotation.SuppressLint;
import android.content.Context;
import android.content.MutableContextWrapper;
import android.graphics.Bitmap;
import android.graphics.Color;
import android.os.Handler;
import android.os.Looper;
import android.view.View;
import android.view.ViewGroup;
import android.widget.FrameLayout;
import android.webkit.CookieManager;
import android.webkit.JavascriptInterface;
import android.webkit.WebResourceRequest;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;

import androidx.webkit.WebViewCompat;
import androidx.webkit.WebViewFeature;

import org.json.JSONObject;

import java.util.HashMap;
import java.util.HashSet;
import java.util.Map;
import java.util.UUID;
import java.util.function.Supplier;

/**
 * The hidden web pages Soranix steers, as the desktop app does with its hidden windows: Spotify's
 * web player (your Spotify library, for Spotify Free) and YouTube Music (the sound for Spotify
 * Free, and YouTube Music itself). Each one is a web view behind the player (it plays and runs,
 * but you see the player), brought to the front only to sign in. The page runs a script of
 * Soranix's before the site's own (as the desktop's preload scripts do), and answers the
 * player's calls (run): the answer comes back through SxHidden.done.
 */
final class HiddenWebs {
    interface Events { void nav(String name, String url, boolean loaded); void answer(String id, String json); void audio(String name, String data); }

    private final Context context;
    private final Supplier<FrameLayout> screen;
    private final Events events;
    private final Map<String, MutableContextWrapper> contexts = new HashMap<>();
    private final Map<String, WebView> views = new HashMap<>();
    private final Map<String, String[]> lastNav = new HashMap<>();   // (where each page is, and whether it has loaded: told again to a page that asks for it again)
    private void nav(String name, String url, boolean loaded) { lastNav.put(name, new String[] { url, String.valueOf(loaded) }); events.nav(name, url, loaded); }
    private final Handler ui = new Handler(Looper.getMainLooper());
    private final java.util.Set<String> shown = java.util.Collections.synchronizedSet(new HashSet<>());
    // ads and tracking (the desktop's list, main.js)
    private static final java.util.regex.Pattern NOT_NEEDED = java.util.regex.Pattern.compile(
            "doubleclick\\.net|googlesyndication\\.com|googleadservices\\.com|google-analytics\\.com|googletagmanager\\.com|/pagead/|/ptracking|/api/stats/(ads|qoe|atr)|/youtubei/v1/log_event|play\\.google\\.com/log");

    /** context: the app's; screen: the open screen's layout (where a page is put to sign in), or null. */
    HiddenWebs(Context context, Supplier<FrameLayout> screen, Events events) {
        this.context = context; this.screen = screen; this.events = events;
    }

    /** The view called name: made on first use (its start script added), loading url. */
    @SuppressLint({"SetJavaScriptEnabled", "JavascriptInterface"})
    WebView open(String name, String url, String userAgent, String startScript) {
        WebView w = views.get(name);
        if (w != null) {
            // (asked for again by a page that has loaded again, a service switch: that page doesn't know this one has loaded
            //  already, and would wait the 20 seconds it allows for it before every call)
            String[] was = lastNav.get(name);
            if (was != null) events.nav(name, was[0], Boolean.parseBoolean(was[1]));
            return w;
        }
        MutableContextWrapper wrapper = new MutableContextWrapper(context);   // (the screen's, while it shows the page: sign-in needs it)
        contexts.put(name, wrapper);
        w = new WebView(wrapper);
        WebSettings s = w.getSettings();
        s.setJavaScriptEnabled(true);
        s.setDomStorageEnabled(true);
        s.setMediaPlaybackRequiresUserGesture(false);
        s.setLoadWithOverviewMode(true);
        s.setUseWideViewPort(true);
        lookLike(s, userAgent);
        // (a web view tells every site which app it's in, X-Requested-With; Google's sign-in turns
        //  app browsers away by it: left out, as a browser would)
        if (WebViewFeature.isFeatureSupported(WebViewFeature.REQUESTED_WITH_HEADER_ALLOW_LIST))
            androidx.webkit.WebSettingsCompat.setRequestedWithHeaderOriginAllowList(s, new HashSet<>());
        CookieManager.getInstance().setAcceptThirdPartyCookies(w, true);
        w.setBackgroundColor(Color.BLACK);
        w.addJavascriptInterface(new Object() {
            @JavascriptInterface public void done(String id, String json) { events.answer(id, json); }
            // the music's waveform (a short slice, base64), for the player's visualizers
            @JavascriptInterface public void audio(String data) { events.audio(name, data); }
        }, "SxHidden");
        if (startScript != null && !startScript.isEmpty() && WebViewFeature.isFeatureSupported(WebViewFeature.DOCUMENT_START_SCRIPT)) {
            HashSet<String> rules = new HashSet<>();
            rules.add("*");
            WebViewCompat.addDocumentStartJavaScript(w, startScript, rules);
        }
        final WebView view = w;
        w.setWebViewClient(new WebViewClient() {
            @Override public void onPageStarted(WebView v, String u, Bitmap f) { nav(name, u, false); }
            @Override public void onPageFinished(WebView v, String u) { nav(name, u, true); }
            @Override public void doUpdateVisitedHistory(WebView v, String u, boolean reload) { nav(name, u, false); }
            @Override public boolean shouldOverrideUrlLoading(WebView v, WebResourceRequest r) { return false; }
            // its process stopped (memory): this page is dropped, not the app (it's made again
            // when it's next asked for)
            @Override public boolean onRenderProcessGone(WebView v, android.webkit.RenderProcessGoneDetail d) {
                ui.post(() -> close(name));
                events.nav(name, "gone:", true); lastNav.remove(name);
                return true;
            }
            // Nobody looks at these pages, so (as on the desktop) they load no pictures, ads or
            // tracking: less memory, processor and network for the music. Shown (signing in),
            // everything loads.
            @Override public android.webkit.WebResourceResponse shouldInterceptRequest(WebView v, WebResourceRequest r) {
                if (shown.contains(name)) return null;
                String u = r.getUrl().toString();
                String accept = r.getRequestHeaders() == null ? null : r.getRequestHeaders().get("Accept");
                boolean image = accept != null && accept.startsWith("image/") || u.matches("(?i).*\\.(png|jpe?g|webp|gif|svg|ico)(\\?.*)?$");
                if ((image && !r.isForMainFrame()) || NOT_NEEDED.matcher(u).find() || u.startsWith("https://music.youtube.com/sw.js"))
                    return new android.webkit.WebResourceResponse("text/plain", "utf-8", 204, "No Content", new HashMap<>(), new java.io.ByteArrayInputStream(new byte[0]));
                return null;
            }
        });
        // (no window of its own: it runs and plays unseen; only signing in puts it on the screen, show())
        w.setAlpha(0f);
        w.setVisibility(View.INVISIBLE);
        views.put(name, view);
        w.loadUrl(url);
        return w;
    }

    WebView get(String name) { return views.get(name); }

    /** Which browser the page says it is ('' = the phone's own). */
    void userAgent(String name, String ua) {
        WebView w = views.get(name);
        if (w != null) lookLike(w.getSettings(), ua);
    }

    // The browser's name, and the details sent with it (its "client hints": brand, system,
    // processor, mobile or not), to agree: a desktop name with Android WebView's own details is
    // a browser that doesn't add up, and YouTube stops such a player's songs after about 43 s
    // (its player check fails). The name comes from the page (android-hidden.js: desktop Chrome on
    // this device's own Linux and processor); the details here are read from that name.
    // '' = the phone's own, both.
    private static void lookLike(WebSettings s, String ua) {
        s.setUserAgentString(ua == null || ua.isEmpty() ? null : ua);
        if (!WebViewFeature.isFeatureSupported(WebViewFeature.USER_AGENT_METADATA)) return;
        java.util.regex.Matcher sys = java.util.regex.Pattern.compile("\\((Windows NT [^;)]*|X11; Linux ([^;)]*))").matcher(ua == null ? "" : ua);
        androidx.webkit.UserAgentMetadata md;
        if (sys.find()) {
            boolean windows = sys.group(1).startsWith("Windows");
            String cpu = windows ? "x86_64" : sys.group(2).trim();
            java.util.regex.Matcher m = java.util.regex.Pattern.compile("Chrome/(\\d+)").matcher(ua);
            String major = m.find() ? m.group(1) : "140", full = major + ".0.0.0";
            java.util.List<androidx.webkit.UserAgentMetadata.BrandVersion> brands = java.util.Arrays.asList(
                    brand("Google Chrome", major, full), brand("Chromium", major, full), brand("Not/A)Brand", "24", "24.0.0.0"));
            md = new androidx.webkit.UserAgentMetadata.Builder().setBrandVersionList(brands).setFullVersion(full)
                    .setPlatform(windows ? "Windows" : "Linux").setPlatformVersion(windows ? "15.0.0" : "")
                    .setArchitecture(cpu.startsWith("arm") || cpu.startsWith("aarch") ? "arm" : "x86")
                    .setBitness(cpu.contains("64") ? 64 : 32)
                    .setModel("").setMobile(false).setWow64(false).build();
        } else md = new androidx.webkit.UserAgentMetadata.Builder().build();
        androidx.webkit.WebSettingsCompat.setUserAgentMetadata(s, md);
    }
    private static androidx.webkit.UserAgentMetadata.BrandVersion brand(String name, String major, String full) {
        return new androidx.webkit.UserAgentMetadata.BrandVersion.Builder().setBrand(name).setMajorVersion(major).setFullVersion(full).build();
    }

    void load(String name, String url) { WebView w = views.get(name); if (w != null) w.loadUrl(url); }

    /** On the screen in front of the player (to sign in), or away again (it goes on running unseen). */
    void show(String name, boolean on) {
        WebView w = views.get(name);
        if (w == null) return;
        FrameLayout root = screen.get();
        if (on) {
            shown.add(name);
            if (root == null) { android.util.Log.w("Soranix", "hidden page " + name + " to be shown, and no screen is open"); return; }
            contexts.get(name).setBaseContext(root.getContext());
            w.setVisibility(View.VISIBLE); w.setAlpha(1f);
            if (w.getParent() != null) ((ViewGroup) w.getParent()).removeView(w);
            root.addView(w, new FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
            w.requestFocus();
        } else {
            shown.remove(name);
            if (w.getParent() != null) ((ViewGroup) w.getParent()).removeView(w);
            contexts.get(name).setBaseContext(context);
            w.setAlpha(0f);
            w.setVisibility(View.INVISIBLE);
        }
    }

    /** The screen is closing: a page on it goes back to running unseen. */
    void takeOffScreen() { for (String n : new java.util.ArrayList<>(shown)) show(n, false); }

    void closeAll() { for (String n : new java.util.ArrayList<>(views.keySet())) close(n); }

    void close(String name) {
        WebView w = views.remove(name);
        if (w == null) return;
        if (w.getParent() != null) ((ViewGroup) w.getParent()).removeView(w);
        contexts.remove(name);
        w.destroy();
    }

    String url(String name) { WebView w = views.get(name); return w == null ? "" : String.valueOf(w.getUrl()); }

    /** Runs js (an expression; a promise is waited for) in the view; the answer comes to events.answer(id). */
    String run(String name, String js) {
        WebView w = views.get(name);
        if (w == null) return null;
        String id = UUID.randomUUID().toString();
        String wrapped = "(async () => { let r; try { r = { v: await (" + js + ") }; } catch (e) { r = { e: String(e && e.message || e) }; }"
                + " try { SxHidden.done(" + JSONObject.quote(id) + ", JSON.stringify(r)); } catch (e) { SxHidden.done(" + JSONObject.quote(id) + ", JSON.stringify({ e: 'answer not readable' })); } })(); 0";
        w.evaluateJavascript(wrapped, null);
        return id;
    }

    /** Runs a script in the view as it is (not an expression; nothing comes back). */
    boolean exec(String name, String code) {
        WebView w = views.get(name);
        if (w == null) return false;
        w.evaluateJavascript(code, null);
        return true;
    }

    void post(Runnable r) { ui.post(r); }

    static boolean hasCookie(String url, String name) {
        String all = CookieManager.getInstance().getCookie(url);
        if (all == null) return false;
        for (String c : all.split(";")) if (c.trim().startsWith(name + "=")) return true;
        return false;
    }

    /** Signs out of a site: every cookie of these addresses expired. */
    static void clearCookies(String[] urls) {
        CookieManager cm = CookieManager.getInstance();
        for (String u : urls) {
            String all = cm.getCookie(u);
            if (all == null) continue;
            String host = android.net.Uri.parse(u).getHost();
            for (String c : all.split(";")) {
                String n = c.split("=", 2)[0].trim();
                if (n.isEmpty()) continue;
                String gone = n + "=; Expires=Thu, 01 Jan 1970 00:00:00 GMT; Path=/";
                cm.setCookie(u, gone);
                if (host != null) {
                    cm.setCookie(u, gone + "; Domain=" + host);
                    String[] parts = host.split("\\.");
                    if (parts.length >= 2) cm.setCookie(u, gone + "; Domain=." + parts[parts.length - 2] + "." + parts[parts.length - 1]);
                }
            }
        }
        cm.flush();
    }
}
