package com.soranix.mobile;

import android.webkit.JavascriptInterface;

import org.json.JSONException;
import org.json.JSONObject;

import java.util.ArrayDeque;
import java.util.Iterator;
import java.util.Set;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.function.LongSupplier;

/**
 * What the page asks of Android, and Android's answers: the other end of web/host-bridge.js (what
 * Capacitor's JavaScript was). The page's web view has this as SxBridge: call(id, plugin, method,
 * argsJson) and listen(plugin, event), both called on a web view thread. Each call is handed to the
 * handler with a Reply, which can be answered at once or later, on any thread, once. An answer, and
 * what Android tells the page (emit), go back to the page as a line of JavaScript for the page's
 * own run().
 */
final class PageBridge {
    /** Runs JavaScript in the page (the page's side makes sure it is the main thread). */
    interface Page { void run(String js); }

    /** What is asked: plugin.method(args). Answer with the reply; a throw rejects the call. */
    interface Handler { void handle(String plugin, String method, JSONObject args, Reply reply) throws Exception; }

    /** The answer to one call: once only, from any thread. */
    interface Reply {
        void resolve(JSONObject result);
        void reject(String message, String code);
    }

    private final Page page;
    private final Handler handler;
    private final Set<String> listening = ConcurrentHashMap.newKeySet();
    private final LongSupplier clock;

    // what Android said before the page was listening to it (see emitOrKeep)
    private static final int KEEP_MAX = 20;
    private static final long KEEP_MS = 60_000;
    private static final class Kept { final String plugin, event, json; final long at; Kept(String p, String e, String j, long a) { plugin = p; event = e; json = j; at = a; } }
    private final ArrayDeque<Kept> kept = new ArrayDeque<>();

    PageBridge(Page page, Handler handler) { this(page, handler, System::currentTimeMillis); }

    PageBridge(Page page, Handler handler, LongSupplier clock) { this.page = page; this.handler = handler; this.clock = clock; }

    @JavascriptInterface
    public void call(String id, String plugin, String method, String argsJson) {
        Reply reply = new Reply() {
            private final AtomicBoolean done = new AtomicBoolean();
            @Override public void resolve(JSONObject result) {
                if (done.compareAndSet(false, true)) answer(id, true, result == null ? "{}" : result.toString());
            }
            @Override public void reject(String message, String code) {
                if (!done.compareAndSet(false, true)) return;
                JSONObject e = new JSONObject();
                try {
                    e.put("message", message == null ? "failed" : message);
                    if (code != null) e.put("code", code);
                } catch (JSONException ignored) { }
                answer(id, false, e.toString());
            }
        };
        JSONObject args;
        try {
            args = new JSONObject(argsJson == null || argsJson.isEmpty() ? "{}" : argsJson);
        } catch (JSONException e) {
            reply.reject("bad arguments for " + plugin + "." + method, "BadArguments");
            return;
        }
        try {
            handler.handle(plugin, method, args, reply);
        } catch (Exception e) {
            reply.reject(String.valueOf(e.getMessage()), e.getClass().getSimpleName());
        }
    }

    @JavascriptInterface
    public void listen(String plugin, String event) {
        listening.add(plugin + "." + event);
        flush(plugin, event);
    }

    boolean listening(String plugin, String event) { return listening.contains(plugin + "." + event); }

    /** The page is a new document (it loaded, or loaded again): what the old one listened to is gone. */
    void reset() { listening.clear(); }

    /** Tells the page, if it listens to this. */
    void emit(String plugin, String event, JSONObject data) {
        if (!listening(plugin, event)) return;
        send(plugin, event, data == null ? "{}" : data.toString());
    }

    /**
     * Tells the page, and if it isn't listening yet, keeps it for when it is: a media button pressed
     * while the page is still loading (the car, or a headphone button, woke the app) is not lost.
     * What waits is kept through a page reload, for a minute and twenty events at most.
     */
    void emitOrKeep(String plugin, String event, JSONObject data) {
        String json = data == null ? "{}" : data.toString();
        if (listening(plugin, event)) { send(plugin, event, json); return; }
        synchronized (kept) {
            kept.addLast(new Kept(plugin, event, json, clock.getAsLong()));
            while (kept.size() > KEEP_MAX) kept.removeFirst();
        }
    }

    // the page has begun to listen: what waited for it
    private void flush(String plugin, String event) {
        java.util.List<String> due = new java.util.ArrayList<>();
        synchronized (kept) {
            long now = clock.getAsLong();
            for (Iterator<Kept> it = kept.iterator(); it.hasNext(); ) {
                Kept k = it.next();
                if (!k.plugin.equals(plugin) || !k.event.equals(event)) continue;
                it.remove();
                if (now - k.at <= KEEP_MS) due.add(k.json);
            }
        }
        for (String json : due) send(plugin, event, json);
    }

    private void send(String plugin, String event, String json) {
        page.run("__sxHost.emit(" + quote(plugin) + "," + quote(event) + "," + quote(json) + ")");
    }

    /** A JavaScript string literal (Android's JSON writer leaves the line and paragraph separators raw, which old engines end a string at). */
    private static String quote(String s) {
        return JSONObject.quote(s).replace("\u2028", "\\u2028").replace("\u2029", "\\u2029");
    }

    private void answer(String id, boolean ok, String json) {
        page.run("__sxHost.reply(" + quote(id) + "," + ok + "," + quote(json) + ")");
    }
}
