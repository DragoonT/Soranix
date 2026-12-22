package com.soranix.mobile;

import static org.junit.Assert.*;

import org.json.JSONArray;
import org.json.JSONObject;
import org.junit.After;
import org.junit.Before;
import org.junit.Test;
import org.junit.runner.RunWith;
import org.robolectric.RobolectricTestRunner;
import org.robolectric.annotation.Config;

import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.net.InetAddress;
import java.net.ServerSocket;
import java.net.Socket;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.nio.charset.StandardCharsets;
import java.util.Base64;
import java.util.concurrent.atomic.AtomicReference;
import java.util.zip.GZIPOutputStream;

/** NativeHttp: the page's web requests (what Capacitor's CapacitorHttp did), against a local server. */
@RunWith(RobolectricTestRunner.class)
@Config(sdk = 34)
public class NativeHttpTest {
    /** A small web server for the tests: a handler per path, one answer per connection. */
    static class Ex {
        String method, path, rawQuery; final Map<String, String> req = new HashMap<>(); byte[] body = new byte[0];
        int code = 200; final List<String[]> out = new ArrayList<>(); byte[] answer = new byte[0];
        InputStream getRequestBody() { return new java.io.ByteArrayInputStream(body); }
        Hdr getRequestHeaders() { return new Hdr(req); }
        Hdr getResponseHeaders() { return new Hdr(null) { @Override void add(String k, String v) { out.add(new String[] { k, v }); } }; }
        java.net.URI getRequestURI() { return java.net.URI.create(path + (rawQuery == null ? "" : "?" + rawQuery)); }
    }
    static class Hdr { final Map<String, String> m; Hdr(Map<String, String> m) { this.m = m; } String getFirst(String k) { return m == null ? null : m.get(k.toLowerCase()); } void add(String k, String v) { } }
    interface Handler { void handle(Ex x) throws Exception; }
    static class Srv {
        final ServerSocket ss; final Map<String, Handler> routes = new HashMap<>(); volatile boolean on = true;
        Srv() throws IOException { ss = new ServerSocket(0, 20, InetAddress.getByName("127.0.0.1")); }
        void createContext(String path, Handler h) { routes.put(path, h); }
        int port() { return ss.getLocalPort(); }
        void start() { Thread t = new Thread(() -> { while (on) { try { Socket c = ss.accept(); new Thread(() -> serve(c)).start(); } catch (IOException e) { return; } } }); t.setDaemon(true); t.start(); }
        void stop() { on = false; try { ss.close(); } catch (IOException e) { } }
        void serve(Socket c) {
            try (Socket k = c) {
                InputStream in = k.getInputStream();
                StringBuilder head = new StringBuilder(); int b, prev = 0, n = 0;
                while ((b = in.read()) != -1) { head.append((char) b); if (b == '\n' && prev == '\r' && head.toString().endsWith("\r\n\r\n")) break; prev = b; n++; }
                String[] lines = head.toString().split("\r\n"); String[] rl = lines[0].split(" ");
                Ex x = new Ex(); x.method = rl[0]; int q = rl[1].indexOf('?'); x.path = q < 0 ? rl[1] : rl[1].substring(0, q); x.rawQuery = q < 0 ? null : rl[1].substring(q + 1);
                for (int i = 1; i < lines.length; i++) { int c2 = lines[i].indexOf(':'); if (c2 > 0) x.req.put(lines[i].substring(0, c2).trim().toLowerCase(), lines[i].substring(c2 + 1).trim()); }
                int len = x.req.containsKey("content-length") ? Integer.parseInt(x.req.get("content-length")) : 0;
                x.body = in.readNBytes(len);
                Handler h = routes.get(x.path);
                if (h == null) { x.code = 404; } else h.handle(x);
                java.io.OutputStream o = k.getOutputStream();
                StringBuilder r = new StringBuilder("HTTP/1.1 " + x.code + " X\r\n");
                for (String[] kv : x.out) r.append(kv[0]).append(": ").append(kv[1]).append("\r\n");
                r.append("Content-Length: ").append(x.answer.length).append("\r\nConnection: close\r\n\r\n");
                o.write(r.toString().getBytes(StandardCharsets.ISO_8859_1)); o.write(x.answer); o.flush();
            } catch (Exception e) { }
        }
    }
    Srv server;
    String base;
    final AtomicReference<String> seenBody = new AtomicReference<>(), seenUa = new AtomicReference<>(),
            seenQuery = new AtomicReference<>(), seenAuth = new AtomicReference<>(), seenType = new AtomicReference<>();

    static void send(Ex x, int code, String type, byte[] body) throws IOException {
        if (type != null) x.out.add(new String[] { "Content-Type", type });
        x.code = code; x.answer = body;
    }
    static byte[] read(InputStream in) throws IOException { ByteArrayOutputStream o = new ByteArrayOutputStream(); byte[] b = new byte[4096]; int n; while ((n = in.read(b)) > 0) o.write(b, 0, n); return o.toByteArray(); }

    @Before public void up() throws Exception {
        server = new Srv();
        server.createContext("/text", x -> send(x, 200, "text/plain", "line one\nline two\n".getBytes(StandardCharsets.UTF_8)));
        server.createContext("/cookies", x -> { x.out.add(new String[] { "Set-Cookie", "a=1; Path=/" }); x.out.add(new String[] { "Set-Cookie", "b=2; Path=/" }); send(x, 200, "text/plain", "ok".getBytes()); });
        server.createContext("/json", x -> send(x, 200, "application/json; charset=utf-8", "{\"a\":1,\"b\":[1,2]}".getBytes()));
        server.createContext("/jsonAsText", x -> send(x, 200, "text/plain", "{\"a\":1}".getBytes()));
        server.createContext("/missing", x -> send(x, 404, "text/plain", "nothing here".getBytes()));
        server.createContext("/echo", x -> {
            seenBody.set(new String(read(x.getRequestBody()), StandardCharsets.UTF_8));
            seenUa.set(x.getRequestHeaders().getFirst("User-Agent")); seenQuery.set(x.getRequestURI().getRawQuery());
            seenAuth.set(x.getRequestHeaders().getFirst("Authorization")); seenType.set(x.getRequestHeaders().getFirst("Content-Type"));
            send(x, 200, "text/plain", "echoed".getBytes());
        });
        server.createContext("/a", x -> { x.out.add(new String[] { "Location", "/b" }); send(x, 302, null, new byte[0]); });
        server.createContext("/b", x -> send(x, 200, "text/plain", "arrived".getBytes()));
        server.createContext("/slow", x -> { try { Thread.sleep(1500); } catch (InterruptedException e) { } send(x, 200, "text/plain", "late".getBytes()); });
        server.createContext("/bytes", x -> send(x, 200, "application/octet-stream", new byte[] { 0, 1, 2, (byte) 250 }));
        server.createContext("/gzip", x -> {
            ByteArrayOutputStream o = new ByteArrayOutputStream();
            try (GZIPOutputStream g = new GZIPOutputStream(o)) { g.write("squeezed".getBytes()); }
            x.out.add(new String[] { "Content-Encoding", "gzip" }); send(x, 200, "text/plain", o.toByteArray());
        });
        server.start();
        base = "http://127.0.0.1:" + server.port();
    }
    @After public void down() { server.stop(); }

    static JSONObject o(String json) throws Exception { return new JSONObject(json); }
    JSONObject get(String path) throws Exception { return NativeHttp.request(o("{\"url\":\"" + base + path + "\"}"), "Phone/1"); }

    @Test public void textIsReadAsItIs() throws Exception {
        JSONObject r = get("/text");
        assertEquals(200, r.getInt("status"));
        assertEquals("line one\nline two\n", r.getString("data"));   // (trailing newline kept)
        assertEquals(base + "/text", r.getString("url"));
        assertFalse(r.has("error"));
    }

    @Test public void headersComeBackAndSeveralSetCookiesAreJoined() throws Exception {
        JSONObject r = get("/cookies");
        JSONObject h = r.getJSONObject("headers");
        String c = h.optString("Set-Cookie", h.optString("set-cookie"));
        assertEquals("a=1; Path=/, b=2; Path=/", c);   // (as Capacitor joined them: the page reads this)
        assertTrue(h.toString().toLowerCase().contains("content-type"));
    }

    @Test public void jsonAnswersAreParsedWhateverTheResponseType() throws Exception {
        JSONObject r = get("/json");
        assertEquals(1, r.getJSONObject("data").getInt("a"));
        assertEquals(2, r.getJSONObject("data").getJSONArray("b").getInt(1));
        JSONObject t = NativeHttp.request(o("{\"url\":\"" + base + "/json\",\"responseType\":\"text\"}"), null);
        assertTrue("an answer that says it is JSON is parsed (as Capacitor did)", t.get("data") instanceof JSONObject);
    }

    @Test public void textThatLooksLikeJsonStaysTextUnlessAskedForJson() throws Exception {
        assertEquals("{\"a\":1}", get("/jsonAsText").getString("data"));
        JSONObject j = NativeHttp.request(o("{\"url\":\"" + base + "/jsonAsText\",\"responseType\":\"json\"}"), null);
        assertEquals(1, j.getJSONObject("data").getInt("a"));
    }

    @Test public void anErrorStatusWithABodyIsAnAnswerMarkedAsAnError() throws Exception {
        JSONObject r = get("/missing");
        assertEquals(404, r.getInt("status"));
        assertEquals("nothing here", r.getString("data"));
        assertTrue(r.getBoolean("error"));
    }

    @Test public void postedTextGoesAsItIs() throws Exception {
        NativeHttp.request(o("{\"url\":\"" + base + "/echo\",\"method\":\"POST\",\"headers\":{\"Content-Type\":\"text/plain\"},\"data\":\"hello 🎵\"}"), null);
        assertEquals("hello 🎵", seenBody.get());
        assertEquals("text/plain", seenType.get());
    }

    @Test public void postedTextWithNoContentTypeIsStillSent() throws Exception {
        NativeHttp.request(o("{\"url\":\"" + base + "/echo\",\"method\":\"POST\",\"data\":\"body\"}"), null);
        assertEquals("body", seenBody.get());   // (Capacitor sent nothing without a Content-Type: a bug, not a rule)
    }

    @Test public void aFormObjectIsEncoded() throws Exception {
        NativeHttp.request(o("{\"url\":\"" + base + "/echo\",\"method\":\"POST\",\"headers\":{\"Content-Type\":\"application/x-www-form-urlencoded\"},\"data\":{\"a\":\"1 2\",\"b\":\"x&y\"}}"), null);
        assertEquals("a=1+2&b=x%26y", seenBody.get());
    }

    @Test public void aJsonObjectIsSentAsJson() throws Exception {
        NativeHttp.request(o("{\"url\":\"" + base + "/echo\",\"method\":\"PUT\",\"headers\":{\"content-type\":\"application/json\"},\"data\":{\"a\":[1,2]}}"), null);
        assertEquals("{\"a\":[1,2]}", seenBody.get());
    }

    @Test public void paramsAreAddedToTheAddressAndEncoded() throws Exception {
        NativeHttp.request(o("{\"url\":\"" + base + "/echo?x=1\",\"params\":{\"q\":\"a b&c\"}}"), null);
        assertEquals("x=1&q=a%20b%26c", seenQuery.get());
    }

    @Test public void requestHeadersAreSent() throws Exception {
        NativeHttp.request(o("{\"url\":\"" + base + "/echo\",\"headers\":{\"Authorization\":\"Bearer t\"}}"), null);
        assertEquals("Bearer t", seenAuth.get());
    }

    @Test public void redirectsAreFollowedUnlessDisabled() throws Exception {
        JSONObject r = get("/a");
        assertEquals("arrived", r.getString("data"));
        assertEquals(base + "/b", r.getString("url"));
        JSONObject n = NativeHttp.request(o("{\"url\":\"" + base + "/a\",\"disableRedirects\":true}"), null);
        assertEquals(302, n.getInt("status"));
        assertEquals("/b", n.getJSONObject("headers").optString("Location"));
    }

    @Test public void theUserAgentIsThePhonesUnlessOneIsGiven() throws Exception {
        NativeHttp.request(o("{\"url\":\"" + base + "/echo\"}"), "Phone/1");
        assertEquals("Phone/1", seenUa.get());
        NativeHttp.request(o("{\"url\":\"" + base + "/echo\",\"headers\":{\"user-agent\":\"Mine/2\"}}"), "Phone/1");
        assertEquals("Mine/2", seenUa.get());
        NativeHttp.request(o("{\"url\":\"" + base + "/echo\",\"headers\":{\"x-cap-user-agent\":\"Page/3\"}}"), "Phone/1");
        assertEquals("the page's own name, set in JavaScript, is used (a web view drops it)", "Page/3", seenUa.get());
    }

    @Test public void aSlowServerTimesOutWhenAskedTo() throws Exception {
        long t = System.currentTimeMillis();
        try { NativeHttp.request(o("{\"url\":\"" + base + "/slow\",\"readTimeout\":300}"), null); fail("should time out"); }
        catch (java.net.SocketTimeoutException expected) { }
        assertTrue(System.currentTimeMillis() - t < 1400);
    }

    @Test public void anUnreachableServerIsAnError() throws Exception {
        server.stop();
        try { get("/text"); fail("should not connect"); } catch (IOException expected) { }
    }

    @Test public void bytesComeBackAsBase64() throws Exception {
        JSONObject r = NativeHttp.request(o("{\"url\":\"" + base + "/bytes\",\"responseType\":\"arraybuffer\"}"), null);
        assertArrayEquals(new byte[] { 0, 1, 2, (byte) 250 }, Base64.getMimeDecoder().decode(r.getString("data")));
    }

    @Test public void gzippedAnswersAreUnpacked() throws Exception {
        assertEquals("squeezed", get("/gzip").getString("data"));
    }

    @Test public void parseJsonKeepsCapacitorsRules() throws Exception {
        assertEquals(JSONObject.NULL, NativeHttp.parseJson("null"));
        assertEquals(true, NativeHttp.parseJson("true"));
        assertEquals("", NativeHttp.parseJson("  "));
        assertEquals("quoted", NativeHttp.parseJson("\"quoted\""));
        assertEquals(42, NativeHttp.parseJson("42"));
        assertEquals(1.5, (Double) NativeHttp.parseJson("1.5"), 0);
        assertTrue(NativeHttp.parseJson("[1,2]") instanceof JSONArray);
        assertEquals("not json {", NativeHttp.parseJson("not json {"));
    }
}
