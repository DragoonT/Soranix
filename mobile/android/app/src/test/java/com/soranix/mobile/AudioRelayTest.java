package com.soranix.mobile;

import static org.junit.Assert.*;

import org.junit.After;
import org.junit.BeforeClass;
import org.junit.Test;

import java.io.BufferedReader;
import java.io.ByteArrayOutputStream;
import java.io.InputStream;
import java.io.InputStreamReader;
import java.io.OutputStream;
import java.net.InetAddress;
import java.net.ServerSocket;
import java.net.Socket;
import java.net.URL;
import java.net.URLEncoder;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.function.Function;

/**
 * The audio relay (AudioRelay.java), on this computer: a real relay, asked by a socket the way
 * the player's page asks it, with small stand-in music servers (Upstream) behind it.
 * Run with: cd mobile/android && ./gradlew testDebugUnitTest
 */
public class AudioRelayTest {

    // ---- a stand-in server: answers each request with what the test says, and keeps the requests
    static final class Upstream implements AutoCloseable {
        final ServerSocket server;
        final List<Map<String, String>> asked = new ArrayList<>();
        Upstream(Function<Map<String, String>, String> answer) throws Exception {
            server = new ServerSocket(0, 16, InetAddress.getByName("127.0.0.1"));
            Thread t = new Thread(() -> {
                while (!server.isClosed()) {
                    try (Socket s = server.accept()) {
                        BufferedReader in = new BufferedReader(new InputStreamReader(s.getInputStream(), StandardCharsets.ISO_8859_1));
                        Map<String, String> req = new LinkedHashMap<>();
                        String first = in.readLine();
                        if (first == null) continue;
                        req.put(":path", first.split(" ")[1]);
                        String line;
                        while ((line = in.readLine()) != null && !line.isEmpty()) {
                            int c = line.indexOf(':');
                            req.put(line.substring(0, c).trim().toLowerCase(Locale.ROOT), line.substring(c + 1).trim());
                        }
                        synchronized (asked) { asked.add(req); }
                        OutputStream out = s.getOutputStream();
                        out.write(answer.apply(req).getBytes(StandardCharsets.ISO_8859_1));
                        out.flush();
                    } catch (Exception e) {
                        // (closed at the end of a test)
                    }
                }
            }, "upstream");
            t.setDaemon(true);
            t.start();
        }
        String base() { return "http://127.0.0.1:" + server.getLocalPort(); }
        String hostPort() { return "127.0.0.1:" + server.getLocalPort(); }
        @Override public void close() throws Exception { server.close(); }
    }

    static String ok(String body, String... headers) {
        StringBuilder h = new StringBuilder("HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nContent-Length: " + body.length() + "\r\n");
        for (String x : headers) h.append(x).append("\r\n");
        return h.append("Connection: close\r\n\r\n").append(body).toString();
    }
    static String redirect(String to) {
        return "HTTP/1.1 302 Found\r\nLocation: " + to + "\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
    }

    // ---- the relay's answer to one request
    static final class Answer {
        String status = "";
        final Map<String, String> headers = new LinkedHashMap<>();
        String body = "";
        int code() { String[] p = status.split(" "); return p.length > 1 ? Integer.parseInt(p[1]) : -1; }
    }
    static int port;

    @BeforeClass public static void startRelay() throws Exception { port = AudioRelay.start(); }
    private final List<Upstream> servers = new ArrayList<>();
    @After public void stopServers() throws Exception {
        for (Upstream u : servers) { u.close(); AudioRelay.extraHosts.remove(u.hostPort()); AudioRelay.extraHosts.remove("localhost:" + u.server.getLocalPort()); }
        AudioRelay.isPrivateHost = AudioRelay::privateHost;
    }
    Upstream upstream(Function<Map<String, String>, String> answer, boolean allow) throws Exception {
        Upstream u = new Upstream(answer);
        servers.add(u);
        if (allow) AudioRelay.extraHosts.add(u.hostPort());
        return u;
    }

    /** The relay's address for a link, as the page is given it (SoranixNative.relay): with its secret. */
    static String relayPath(String link) throws Exception {
        return "/" + AudioRelay.SECRET + "/a?u=" + URLEncoder.encode(link, "UTF-8");
    }

    static Answer ask(String method, String path, String... headers) throws Exception {
        try (Socket s = new Socket("127.0.0.1", port)) {
            s.setSoTimeout(10000);
            StringBuilder req = new StringBuilder(method + " " + path + " HTTP/1.1\r\nHost: 127.0.0.1:" + port + "\r\n");
            for (String h : headers) req.append(h).append("\r\n");
            s.getOutputStream().write(req.append("\r\n").toString().getBytes(StandardCharsets.ISO_8859_1));
            InputStream in = s.getInputStream();
            ByteArrayOutputStream all = new ByteArrayOutputStream();
            byte[] buf = new byte[8192];
            int n;
            while ((n = in.read(buf)) > 0) all.write(buf, 0, n);
            String raw = all.toString("ISO-8859-1");
            Answer a = new Answer();
            int end = raw.indexOf("\r\n\r\n");
            if (end < 0) { a.status = raw; return a; }
            String[] lines = raw.substring(0, end).split("\r\n");
            a.status = lines[0];
            for (int i = 1; i < lines.length; i++) {
                int c = lines[i].indexOf(':');
                a.headers.put(lines[i].substring(0, c).trim().toLowerCase(Locale.ROOT), lines[i].substring(c + 1).trim());
            }
            a.body = raw.substring(end + 4);
            return a;
        }
    }

    // ---------------------------------------------------------------- which servers are relayed

    @Test public void allowsPandorasServers() throws Exception {
        assertTrue(AudioRelay.allowed(new URL("https://audio-ch1-t1-1-v4v6.pandora.com/access/song.mp3?x=1")));
        assertTrue(AudioRelay.allowed(new URL("https://t1-2.p-cdn.com/images/cover.jpg")));
        assertTrue(AudioRelay.allowed(new URL("https://cont.p-cdn.us/x.m4a")));
    }

    @Test public void refusesOtherServers() throws Exception {
        assertFalse(AudioRelay.allowed(new URL("https://example.com/song.mp3")));
        // (a look-alike name isn't Pandora's)
        assertFalse(AudioRelay.allowed(new URL("https://evilpandora.com/song.mp3")));
        assertFalse(AudioRelay.allowed(new URL("https://pandora.com.example.com/song.mp3")));
        assertFalse(AudioRelay.allowed(new URL("ftp://t1-2.p-cdn.com/song.mp3")));
    }

    @Test public void allowsServersThePlayerWasGiven() throws Exception {
        AudioRelay.extraHosts.add("music.home.lan:4533");
        try {
            assertTrue(AudioRelay.allowed(new URL("http://music.home.lan:4533/rest/stream?id=1")));
            // (the same name on another port is another server)
            assertFalse(AudioRelay.allowed(new URL("http://music.home.lan:9999/rest/stream?id=1")));
        } finally { AudioRelay.extraHosts.remove("music.home.lan:4533"); }
    }

    // ---------------------------------------------------------------- relaying

    @Test public void relaysASongWithTheCrossSiteHeader() throws Exception {
        Upstream u = upstream(r -> ok("ID3-song-bytes"), true);
        Answer a = ask("GET", relayPath(u.base() + "/song.mp3"));
        assertEquals(200, a.code());
        assertEquals("ID3-song-bytes", a.body);
        assertEquals("audio/mpeg", a.headers.get("content-type"));
        assertNotNull("the page's equalizer needs it", a.headers.get("access-control-allow-origin"));
        assertEquals("/song.mp3", u.asked.get(0).get(":path"));
    }

    @Test public void passesSeekingAlong() throws Exception {
        Upstream u = upstream(r -> "HTTP/1.1 206 Partial Content\r\nContent-Type: audio/mpeg\r\nContent-Range: bytes 10-13/100\r\n"
                + "Content-Length: 4\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\nabcd", true);
        Answer a = ask("GET", relayPath(u.base() + "/song.mp3"), "Range: bytes=10-13");
        assertEquals(206, a.code());
        assertEquals("bytes 10-13/100", a.headers.get("content-range"));
        assertEquals("abcd", a.body);
        assertEquals("bytes=10-13", u.asked.get(0).get("range"));
    }

    @Test public void saysItCanSeekWhenTheServerDoesntSay() throws Exception {
        Upstream u = upstream(r -> ok("x"), true);
        assertEquals("bytes", ask("GET", relayPath(u.base() + "/a.mp3")).headers.get("accept-ranges"));
    }

    @Test public void passesTheServersErrorsAlong() throws Exception {
        Upstream u = upstream(r -> "HTTP/1.1 404 Not Found\r\nContent-Length: 4\r\nConnection: close\r\n\r\ngone", true);
        Answer a = ask("GET", relayPath(u.base() + "/missing.mp3"));
        assertEquals(404, a.code());
        assertEquals("gone", a.body);
    }

    @Test public void headGivesNoBody() throws Exception {
        Upstream u = upstream(r -> ok("song"), true);
        Answer a = ask("HEAD", relayPath(u.base() + "/a.mp3"));
        assertEquals(200, a.code());
        assertEquals("", a.body);
    }

    @Test public void refusesServersNotAllowed() throws Exception {
        Upstream u = upstream(r -> ok("secret"), false);
        Answer a = ask("GET", relayPath(u.base() + "/a.mp3"));
        assertEquals(403, a.code());
        assertTrue("nothing was asked of it", u.asked.isEmpty());
    }

    @Test public void followsRedirects() throws Exception {
        Upstream end = upstream(r -> ok("the-stream"), false);
        // (a radio station's address that moves on: where an allowed link leads is allowed)
        Upstream start = upstream(r -> redirect(end.base() + "/live"), true);
        Answer a = ask("GET", relayPath(start.base() + "/listen.pls"));
        assertEquals(200, a.code());
        assertEquals("the-stream", a.body);
    }

    @Test public void followsRelativeRedirects() throws Exception {
        Upstream u = upstream(r -> r.get(":path").equals("/old") ? redirect("/new") : ok("moved-here"), true);
        assertEquals("moved-here", ask("GET", relayPath(u.base() + "/old")).body);
    }

    @Test public void stopsFollowingAfterFiveRedirects() throws Exception {
        Upstream u = upstream(r -> redirect("/again"), true);
        Answer a = ask("GET", relayPath(u.base() + "/start"));
        assertEquals(302, a.code());
        assertEquals("the first and five more, then no further", 6, u.asked.size());
    }

    @Test public void answersTheBrowsersPreflight() throws Exception {
        Answer a = ask("OPTIONS", relayPath("https://t1-2.p-cdn.com/a.mp3"));
        assertEquals(204, a.code());
        assertEquals("Range", a.headers.get("access-control-allow-headers"));
    }

    @Test public void unknownAddressesAreNotFound() throws Exception {
        assertEquals(404, ask("GET", "/" + AudioRelay.SECRET + "/nothing-here").code());
    }

    // ---------------------------------------------------------------- the phone's own music: seeking

    @Test public void wholeFileWithoutARange() {
        assertArrayEquals(new long[]{0, 999}, AudioRelay.byteRange(null, 1000));
    }

    @Test public void rangeFromTo() {
        assertArrayEquals(new long[]{100, 199}, AudioRelay.byteRange("bytes=100-199", 1000));
    }

    @Test public void rangeFromToTheEnd() {
        assertArrayEquals(new long[]{500, 999}, AudioRelay.byteRange("bytes=500-", 1000));
    }

    @Test public void rangePastTheEndIsCut() {
        assertArrayEquals(new long[]{900, 999}, AudioRelay.byteRange("bytes=900-5000", 1000));
    }

    // ---------------------------------------------------------------- bugs found in a review
    // Each was written before its fix, failing (@Ignore until then); the fix took the @Ignore away.

    /** The secret: any app on the phone, or a web page, may use the relay: it must need its secret. */
    @Test public void refusesRelayingWithoutTheSecret() throws Exception {
        Upstream u = upstream(r -> ok("song"), true);
        Answer a = ask("GET", "/a?u=" + URLEncoder.encode(u.base() + "/a.mp3", "UTF-8"));
        assertEquals(403, a.code());
        assertTrue("nothing was asked of the server", u.asked.isEmpty());
    }

    /** The secret: the phone's music, to anyone who asks (/lf/1, /lf/2...): it must need the secret too. */
    @Test public void refusesPhoneMusicWithoutTheSecret() throws Exception {
        assertEquals(403, ask("GET", "/lf/1").code());
        assertEquals(403, ask("GET", "/lf-art/1").code());
    }

    /** The secret: any web page may read what the relay answers (Access-Control-Allow-Origin: *). */
    @Test public void onlySoranixsPageMayReadTheAnswers() throws Exception {
        Upstream u = upstream(r -> ok("song"), true);
        assertEquals("https://127.0.0.1", ask("GET", relayPath(u.base() + "/a.mp3")).headers.get("access-control-allow-origin"));
        assertEquals("https://127.0.0.1", ask("OPTIONS", relayPath(u.base() + "/a.mp3")).headers.get("access-control-allow-origin"));
    }

    /** The secret: a wrong secret is no better than none. */
    @Test public void refusesAWrongSecret() throws Exception {
        Upstream u = upstream(r -> ok("song"), true);
        String wrong = AudioRelay.SECRET.substring(1) + (AudioRelay.SECRET.startsWith("0") ? "1" : "0");
        assertEquals(403, ask("GET", "/" + wrong + "/a?u=" + URLEncoder.encode(u.base() + "/a.mp3", "UTF-8")).code());
        assertEquals(403, ask("GET", "/" + wrong + "/lf/1").code());
        assertTrue(u.asked.isEmpty());
    }

    /** The secret: the secret only counts as the whole first part of the address. */
    @Test public void theSecretMustBeTheWholeFirstPart() throws Exception {
        assertEquals(403, ask("GET", "/" + AudioRelay.SECRET).code());
        assertEquals(403, ask("GET", "/" + AudioRelay.SECRET + "x/lf/1").code());
        assertEquals(403, ask("GET", "/x/" + AudioRelay.SECRET + "/lf/1").code());
        assertEquals(403, ask("OPTIONS", "/a?u=x").code());
    }

    /** The secret: a refusal says nothing a web page could read. */
    @Test public void aRefusalHasNoCrossSiteHeader() throws Exception {
        assertNull(ask("GET", "/lf/1").headers.get("access-control-allow-origin"));
    }

    /** The secret: the address the page is given (SoranixNative: relay, phoneMusic) carries the secret. */
    @Test public void thePagesAddressCarriesTheSecret() throws Exception {
        assertEquals("http://127.0.0.1:" + port + "/" + AudioRelay.SECRET, AudioRelay.base());
        assertTrue("128 random bits, as hex", AudioRelay.SECRET.matches("[0-9a-f]{32}"));
    }

    /** Redirects: a public server (a radio station's) may not send the relay into the phone or the home
     *  network. (Here "localhost" stands for a public server, 127.0.0.1 for the home network.) */
    @Test public void refusesARedirectFromAPublicServerIntoThePrivateNetwork() throws Exception {
        AudioRelay.isPrivateHost = h -> !h.equals("localhost");
        Upstream router = upstream(r -> ok("router admin page"), false);
        Upstream station = upstream(r -> redirect(router.base() + "/admin"), false);
        AudioRelay.extraHosts.add("localhost:" + station.server.getLocalPort());
        Answer a = ask("GET", relayPath("http://localhost:" + station.server.getLocalPort() + "/listen"));
        assertEquals(403, a.code());
        assertTrue("the home network was never asked", router.asked.isEmpty());
    }

    /** Redirects: from one public server to another (radio stations do): still followed. */
    @Test public void followsARedirectFromAPublicServerToAnotherPublicOne() throws Exception {
        AudioRelay.isPrivateHost = h -> false;
        Upstream cdn = upstream(r -> ok("the-stream"), false);
        Upstream station = upstream(r -> redirect("http://localhost:" + cdn.server.getLocalPort() + "/live"), true);
        assertEquals("the-stream", ask("GET", relayPath(station.base() + "/listen")).body);
    }

    /** Redirects: your own server at home may send the relay elsewhere at home (the test above,
     *  followsRedirects, is that: from 127.0.0.1 to 127.0.0.1). */

    /** Redirects: which addresses are this phone's or a private network's (no name lookups for these). */
    @Test public void privateAddresses() {
        for (String h : new String[]{"127.0.0.1", "10.0.0.5", "172.16.3.4", "192.168.1.20", "169.254.10.1", "100.64.0.1", "0.0.0.0", "::1", "fd12:3456::1", "fe80::1"})
            assertTrue(h, AudioRelay.privateHost(h));
        for (String h : new String[]{"8.8.8.8", "151.101.1.1", "172.32.0.1", "100.128.0.1", "2001:4860:4860::8888"})
            assertFalse(h, AudioRelay.privateHost(h));
    }

    /** Redirects: a name that can't be looked up counts as private (refused, not guessed at). */
    @Test public void anUnknownNameCountsAsPrivate() {
        assertTrue(AudioRelay.privateHost("no-such-host.invalid"));
    }

    /** Connections: connections that send nothing (or too many at once) can't tie up the relay without
     *  end: past its limit it says it's busy, and once they're gone it answers again. */
    @Test public void tooManyConnectionsAtOnceAreToldItsBusy() throws Exception {
        Upstream u = upstream(r -> ok("song"), true);
        List<Socket> idle = new ArrayList<>();
        try {
            for (int i = 0; i < AudioRelay.MOST; i++) idle.add(new Socket("127.0.0.1", port));
            Thread.sleep(300);   // (all taken up, waiting for a request line that doesn't come)
            assertEquals(503, ask("GET", relayPath(u.base() + "/a.mp3")).code());
        } finally {
            for (Socket s : idle) s.close();
        }
        Answer a = null;
        for (int i = 0; i < 50; i++) { Thread.sleep(100); a = ask("GET", relayPath(u.base() + "/a.mp3")); if (a.code() == 200) break; }
        assertEquals("answers again once they've gone", 200, a.code());
    }

    /** Connections: a connection that asks for nothing is let go after a few seconds, not kept 30. */
    @Test public void aConnectionThatAsksNothingIsLetGo() throws Exception {
        try (Socket s = new Socket("127.0.0.1", port)) {
            s.setSoTimeout(AudioRelay.REQUEST_WAIT_MS + 3000);
            long t0 = System.currentTimeMillis();
            assertEquals("closed by the relay", -1, s.getInputStream().read());
            long took = System.currentTimeMillis() - t0;
            assertTrue(took + " ms", took >= AudioRelay.REQUEST_WAIT_MS - 200 && took < AudioRelay.REQUEST_WAIT_MS + 2000);
        }
    }

    /** Connections: the relay never runs more than its limit of connections at once. */
    @Test public void neverMoreThanItsLimitOfThreads() throws Exception {
        List<Socket> idle = new ArrayList<>();
        try {
            for (int i = 0; i < AudioRelay.MOST + 10; i++) idle.add(new Socket("127.0.0.1", port));
            Thread.sleep(300);
            // (this relay's own threads: another test's relay, in Robolectric's sandbox, has its own)
            assertTrue(AudioRelay.threads() + " relay threads", AudioRelay.threads() <= AudioRelay.MOST);
            assertTrue("it did take them up", AudioRelay.threads() >= AudioRelay.MOST - 1);
        } finally {
            for (Socket s : idle) s.close();
        }
    }

    /** Seeking: "bytes=-500" is the last 500 bytes, not the first. */
    @Test public void rangeOfTheLastBytes() {
        assertArrayEquals(new long[]{500, 999}, AudioRelay.byteRange("bytes=-500", 1000));
    }

    /** Seeking: more of the end than the file has: the whole file. */
    @Test public void rangeOfMoreLastBytesThanTheFileHas() {
        assertArrayEquals(new long[]{0, 999}, AudioRelay.byteRange("bytes=-5000", 1000));
    }

    /** Seeking: nonsense, or a range that ends before it starts: can't be served (not a broken answer). */
    @Test public void rangesThatMakeNoSense() {
        assertNull(AudioRelay.byteRange("bytes=abc-", 1000));
        assertNull(AudioRelay.byteRange("bytes=500-100", 1000));
        assertNull(AudioRelay.byteRange("bytes=-0", 1000));
        assertNull(AudioRelay.byteRange("bytes=5", 1000));
        assertNull(AudioRelay.byteRange("bytes=1000-", 1000));
    }

    /** Seeking: a range starting past the end can't be served (416), not a negative length. */
    @Test public void rangePastTheEndCantBeServed() {
        assertNull(AudioRelay.byteRange("bytes=2000-", 1000));
    }
}
