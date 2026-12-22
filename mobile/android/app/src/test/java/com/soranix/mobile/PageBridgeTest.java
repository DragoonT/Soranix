package com.soranix.mobile;

import static org.junit.Assert.*;

import org.json.JSONObject;
import org.junit.Before;
import org.junit.Test;
import org.junit.runner.RunWith;
import org.robolectric.RobolectricTestRunner;
import org.robolectric.annotation.Config;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

/** PageBridge: what the page asks of Android (web/host-bridge.js) and Android's answers. */
@RunWith(RobolectricTestRunner.class)
@Config(sdk = 34)
public class PageBridgeTest {
    final List<String> scripts = Collections.synchronizedList(new ArrayList<>());
    final List<String> asked = new ArrayList<>();
    PageBridge.Reply lastReply;
    PageBridge bridge;
    RuntimeException toThrow;

    @Before public void setUp() {
        bridge = new PageBridge(scripts::add, (plugin, method, args, reply) -> {
            asked.add(plugin + "." + method + " " + args);
            lastReply = reply;
            if (toThrow != null) throw toThrow;
        });
    }

    @Test public void aCallReachesTheHandlerWithItsArguments() {
        bridge.call("m:1", "SoranixNative", "read", "{\"name\":\"pandora\"}");
        assertEquals(1, asked.size());
        assertEquals("SoranixNative.read {\"name\":\"pandora\"}", asked.get(0));
    }

    @Test public void resolvingAnswersTheCallWithJsonForThePage() throws Exception {
        bridge.call("m:1", "SoranixNative", "read", "{}");
        lastReply.resolve(new JSONObject().put("value", "x"));
        assertEquals(1, scripts.size());
        assertEquals("__sxHost.reply(\"m:1\",true,\"{\\\"value\\\":\\\"x\\\"}\")", scripts.get(0));
    }

    @Test public void rejectingAnswersWithTheMessageAndTheCode() {
        bridge.call("m:2", "CapacitorHttp", "request", "{}");
        lastReply.reject("Could not reach it", "IOException");
        assertEquals("__sxHost.reply(\"m:2\",false,\"{\\\"message\\\":\\\"Could not reach it\\\",\\\"code\\\":\\\"IOException\\\"}\")", scripts.get(0));
    }

    @Test public void aCallIsAnsweredOnce() throws Exception {
        bridge.call("m:1", "App", "minimizeApp", "{}");
        lastReply.resolve(new JSONObject());
        lastReply.resolve(new JSONObject().put("again", true));
        lastReply.reject("late", null);
        assertEquals(1, scripts.size());
    }

    @Test public void aHandlerThatThrowsRejectsTheCall() {
        toThrow = new IllegalStateException("broken");
        bridge.call("m:3", "SoranixNative", "wake", "{}");
        assertEquals(1, scripts.size());
        assertTrue(scripts.get(0).contains("false"));
        assertTrue(scripts.get(0).contains("broken"));
        assertTrue(scripts.get(0).contains("IllegalStateException"));
    }

    @Test public void argumentsThatAreNotJsonRejectTheCallAndTheHandlerIsNotAsked() {
        bridge.call("m:4", "SoranixNative", "read", "{not json");
        assertTrue(asked.isEmpty());
        assertTrue(scripts.get(0).contains("false"));
    }

    @Test public void textThatNeedsEscapingReachesThePageIntact() throws Exception {
        bridge.call("m:5", "SoranixNative", "read", "{}");
        lastReply.resolve(new JSONObject().put("t", "quote \" backslash \\ newline \n line sep </script>"));
        String js = scripts.get(0);
        assertFalse("a raw line separator would end the script early", js.contains(" "));
        assertFalse(js.contains("\n"));
        assertFalse("nothing in it can close a script tag", js.contains("</script>"));
    }

    @Test public void anEventGoesOnlyToAPageThatListens() throws Exception {
        bridge.emit("SoranixNative", "carAsk", new JSONObject().put("req", 1));
        assertTrue("nobody listens yet", scripts.isEmpty());
        bridge.listen("SoranixNative", "carAsk");
        bridge.emit("SoranixNative", "carAsk", new JSONObject().put("req", 1));
        assertEquals("__sxHost.emit(\"SoranixNative\",\"carAsk\",\"{\\\"req\\\":1}\")", scripts.get(0));
        bridge.emit("SoranixNative", "wake", new JSONObject());
        assertEquals("another event is not heard", 1, scripts.size());
    }

    @Test public void aNewDocumentForgetsWhatTheOldOneListenedTo() {
        bridge.listen("App", "backButton");
        assertTrue(bridge.listening("App", "backButton"));
        bridge.reset();
        assertFalse(bridge.listening("App", "backButton"));
        bridge.emit("App", "backButton", new JSONObject());
        assertTrue(scripts.isEmpty());
    }

    @Test public void callsFromSeveralThreadsAreAllAnswered() throws Exception {
        final int n = 40;
        final List<PageBridge.Reply> replies = Collections.synchronizedList(new ArrayList<>());
        final PageBridge b = new PageBridge(scripts::add, (p, m, a, r) -> replies.add(r));
        Thread[] ts = new Thread[n];
        for (int i = 0; i < n; i++) { final int k = i; ts[i] = new Thread(() -> b.call("t:" + k, "SoranixNative", "read", "{}")); ts[i].start(); }
        for (Thread t : ts) t.join();
        assertEquals(n, replies.size());
        for (PageBridge.Reply r : replies) r.resolve(new JSONObject());
        assertEquals(n, scripts.size());
    }

    // ---------------------------------------------------------------- something said before the page listens

    long now = 1000;
    PageBridge keeping() { return new PageBridge(scripts::add, (p, m, a, r) -> { }, () -> now); }

    @Test public void aButtonPressedBeforeThePageListensWaitsForIt() throws Exception {
        PageBridge b = keeping();
        b.emitOrKeep("SoranixNative", "media", new JSONObject().put("action", "play"));
        assertTrue("nobody to tell yet", scripts.isEmpty());
        b.listen("SoranixNative", "media");
        assertEquals(1, scripts.size());
        assertEquals("__sxHost.emit(\"SoranixNative\",\"media\",\"{\\\"action\\\":\\\"play\\\"}\")", scripts.get(0));
        b.listen("SoranixNative", "media");
        assertEquals("told once", 1, scripts.size());
    }

    @Test public void whatWasKeptIsToldInOrderAndOnlyToTheEventsListener() throws Exception {
        PageBridge b = keeping();
        b.emitOrKeep("SoranixNative", "media", new JSONObject().put("action", "pause"));
        b.emitOrKeep("SoranixNative", "wake", new JSONObject().put("id", 1));
        b.emitOrKeep("SoranixNative", "media", new JSONObject().put("action", "nexttrack"));
        b.listen("SoranixNative", "media");
        assertEquals(2, scripts.size());
        assertTrue(scripts.get(0).contains("pause"));
        assertTrue(scripts.get(1).contains("nexttrack"));
        b.listen("SoranixNative", "wake");
        assertEquals("the other event's own listener", 3, scripts.size());
    }

    @Test public void theListeningPageIsToldAtOnce() throws Exception {
        PageBridge b = keeping();
        b.listen("SoranixNative", "media");
        b.emitOrKeep("SoranixNative", "media", new JSONObject().put("action", "play"));
        assertEquals(1, scripts.size());
    }

    @Test public void aButtonKeptThroughAPageReloadReachesTheNextPage() throws Exception {
        PageBridge b = keeping();
        b.emitOrKeep("SoranixNative", "media", new JSONObject().put("action", "play"));
        b.reset();   // (the page loaded: a new document)
        assertTrue(scripts.isEmpty());
        b.listen("SoranixNative", "media");
        assertEquals(1, scripts.size());
    }

    @Test public void aButtonThatWaitedTooLongIsDroppedAndTheListIsShort() throws Exception {
        PageBridge b = keeping();
        b.emitOrKeep("SoranixNative", "media", new JSONObject().put("action", "play"));
        now += 61_000;   // (a minute later it would be a surprise)
        b.listen("SoranixNative", "media");
        assertTrue(scripts.isEmpty());
        PageBridge c = keeping();
        for (int i = 0; i < 50; i++) c.emitOrKeep("SoranixNative", "media", new JSONObject().put("action", "n" + i));
        c.listen("SoranixNative", "media");
        assertEquals("the latest twenty", 20, scripts.size());
        assertTrue(scripts.get(0).contains("n30"));
        assertTrue(scripts.get(19).contains("n49"));
    }
}
