package com.soranix.mobile;

import static org.junit.Assert.*;

import org.json.JSONArray;
import org.json.JSONObject;
import org.junit.Test;
import org.junit.runner.RunWith;
import org.robolectric.RobolectricTestRunner;
import org.robolectric.annotation.Config;

import java.util.ArrayList;
import java.util.List;

/** Call and Json: a call from the page and its answer (what Capacitor's PluginCall and JSObject were). */
@RunWith(RobolectricTestRunner.class)
@Config(sdk = 34)
public class CallTest {
    final List<String> told = new ArrayList<>();
    final PageBridge.Reply reply = new PageBridge.Reply() {
        @Override public void resolve(JSONObject result) { told.add("ok " + result); }
        @Override public void reject(String message, String code) { told.add("no " + message + " " + code); }
    };
    Call call(String json) throws Exception { return new Call(new JSONObject(json), reply); }

    @Test public void argumentsAreReadWithADefault() throws Exception {
        Call c = call("{\"s\":\"text\",\"i\":7,\"d\":1.5,\"b\":true,\"n\":null,\"o\":{\"x\":1},\"a\":[1,2]}");
        assertEquals("text", c.getString("s", "d"));
        assertEquals("d", c.getString("missing", "d"));
        assertEquals("a null value is the default", "d", c.getString("n", "d"));
        assertNull(c.getString("missing"));
        assertEquals(7, (int) c.getInt("i", 0));
        assertEquals(3, (int) c.getInt("missing", 3));
        assertEquals(1.5, c.getDouble("d", 0.0), 0);
        assertEquals(2.0, c.getDouble("missing", 2.0), 0);
        assertEquals(Boolean.TRUE, c.getBoolean("b", false));
        assertEquals(Boolean.FALSE, c.getBoolean("missing", false));
        assertEquals("a text is not a flag: the default", Boolean.TRUE, call("{\"b\":\"yes\"}").getBoolean("b", true));
        assertEquals(1, c.getObject("o").getInt("x"));
        assertEquals(2, c.getArray("a").length());
        assertNull(c.getArray("missing"));
    }

    @Test public void noArgumentsAtAllIsFine() {
        Call c = new Call(null, reply);
        assertEquals("d", c.getString("x", "d"));
        c.resolve();
        assertEquals("ok {}", told.get(0));
    }

    @Test public void resolveAndRejectGoToTheReply() throws Exception {
        call("{}").resolve(new JSONObject().put("a", 1));
        call("{}").reject("because");
        call("{}").reject("because", "Code");
        assertEquals("ok {\"a\":1}", told.get(0));
        assertEquals("no because null", told.get(1));
        assertEquals("no because Code", told.get(2));
    }

    @Test public void jsonPutsDoNotThrowAndChain() {
        Json j = new Json().put("a", 1).put("b", "x").put("c", true).put("d", 2.5).put("e", 9L);
        assertEquals("{\"a\":1,\"b\":\"x\",\"c\":true,\"d\":2.5,\"e\":9}", j.toString());
        assertFalse("a number that is not a number is left out, not thrown", new Json().put("nan", Double.NaN).has("nan"));
    }

    @Test public void jsonReadsWhatMightNotBeThere() throws Exception {
        Json j = new Json().put("s", "text").put("b", true);
        assertEquals("text", j.getString("s"));
        assertNull("a missing text is null, not an exception", j.getString("missing"));
        assertEquals("fallback", j.getString("missing", "fallback"));
        assertEquals(Boolean.TRUE, j.getBool("b"));
        assertNull(j.getBool("missing"));
        assertNull("a text is not a flag", j.getBool("s"));
    }

    @Test public void jsonFromACopiesAnObject() throws Exception {
        JSONObject src = new JSONObject().put("a", 1).put("arr", new JSONArray().put("x"));
        Json j = Json.from(src);
        assertEquals(1, j.getInt("a"));
        assertEquals("x", j.getJSONArray("arr").getString(0));
        assertEquals(0, Json.from(null).length());
    }
}
