package com.soranix.mobile;

import java.io.BufferedReader;
import java.io.InputStream;
import java.io.InputStreamReader;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.InetAddress;
import java.net.ServerSocket;
import java.net.Socket;
import java.net.URL;
import java.net.URLDecoder;
import java.nio.charset.StandardCharsets;
import java.util.Locale;

/**
 * A tiny audio relay on this phone only (127.0.0.1): the player asks it for
 * http://127.0.0.1:PORT/a?u=<song link>, and it streams the song from the music service with
 * the header the page needs for its equalizer and visualizers (Access-Control-Allow-Origin),
 * which the service's own servers leave out. Seeking works (Range is passed along). Only the
 * music services' own hosts are relayed (Pandora's, and the servers the player was given links to:
 * your Navidrome or Plex server, a radio station's), and where they redirect to, nothing else.
 * Only Soranix's page may use it: every address starts with a secret, new each time the app
 * starts (other apps on the phone, and web pages in its browser, can reach 127.0.0.1 too, and
 * would otherwise be served the phone's whole music library), and only Soranix's page
 * (https://127.0.0.1) may read what it answers.
 */
final class AudioRelay {
    private static ServerSocket server;
    /** The most connections handled at once (the page's player and pictures need about 6). */
    static final int MOST = 24;
    /** How long a connection may take to say what it wants (ms): the page asks at once. */
    static final int REQUEST_WAIT_MS = 5000;
    // (threads made as needed, up to MOST, and let go after a minute unused; none queued: past
    //  MOST, "busy")
    private static final java.util.concurrent.ThreadPoolExecutor POOL = new java.util.concurrent.ThreadPoolExecutor(
            0, MOST, 60, java.util.concurrent.TimeUnit.SECONDS, new java.util.concurrent.SynchronousQueue<>(),
            r -> { Thread t = new Thread(r, "relay"); t.setDaemon(true); return t; });
    /** How many connection threads the relay has now (at most MOST). */
    static int threads() { return POOL.getPoolSize(); }
    /** The page that may read the relay's answers: Soranix's own (capacitor.config.json). */
    static final String ORIGIN = "https://127.0.0.1";
    /** The first part of every address: 128 random bits, new each time the app starts. */
    static final String SECRET = newSecret();
    private static String newSecret() {
        byte[] b = new byte[16];
        new java.security.SecureRandom().nextBytes(b);
        StringBuilder h = new StringBuilder();
        for (byte x : b) h.append(String.format("%02x", x));
        return h.toString();
    }
    /** The relay's address, for the page: http://127.0.0.1:PORT/SECRET (it starts on first use). */
    static String base() throws Exception { return "http://127.0.0.1:" + start() + "/" + SECRET; }
    /** For the phone's own music (/lf/<id>, /lf-art/<id>): PhoneMusic.java. */
    static android.content.Context ctx;
    /** Servers the player was given links to (your Navidrome or Plex server): relayed too. */
    static final java.util.Set<String> extraHosts = java.util.Collections.synchronizedSet(new java.util.HashSet<>());

    static synchronized int start() throws Exception {
        if (server != null) return server.getLocalPort();
        server = new ServerSocket(0, 16, InetAddress.getByName("127.0.0.1"));
        Thread t = new Thread(() -> {
            while (true) {
                try {
                    Socket s = server.accept();
                    try {
                        POOL.execute(() -> handle(s));
                    } catch (java.util.concurrent.RejectedExecutionException busy) {
                        try (Socket b = s) {
                            b.getOutputStream().write("HTTP/1.1 503 Service Unavailable\r\nRetry-After: 1\r\nConnection: close\r\n\r\n".getBytes(StandardCharsets.ISO_8859_1));
                            b.shutdownOutput();
                            // (the request already sent, read: closed with it unread, the answer
                            //  would be lost to a reset)
                            InputStream in = b.getInputStream();
                            in.skip(in.available());
                        } catch (Exception ignored) {
                            // (gone already)
                        }
                    }
                } catch (Exception e) {
                    return;
                }
            }
        }, "relay-accept");
        t.setDaemon(true);
        t.start();
        return server.getLocalPort();
    }

    /** The bytes a Range header asks for ("bytes=from-to", "bytes=from-", "bytes=-last"), of a
     *  file of size bytes: { from, to }, both counted from 0; the whole file without one; null if
     *  it can't be served (past the end, or not a range this understands): 416. */
    static long[] byteRange(String range, long size) {
        if (range == null || !range.startsWith("bytes=")) return new long[]{0, size - 1};
        String[] r = range.substring(6).split("-", 2);
        if (r.length < 2) return null;
        String a = r[0].trim(), b = r[1].trim();
        try {
            if (a.isEmpty()) {
                // the last b bytes
                long last = Long.parseLong(b);
                if (last <= 0 || size == 0) return null;
                return new long[]{Math.max(0, size - last), size - 1};
            }
            long from = Long.parseLong(a), to = b.isEmpty() ? size - 1 : Math.min(size - 1, Long.parseLong(b));
            if (from < 0 || from >= size || to < from) return null;
            return new long[]{from, to};
        } catch (NumberFormatException e) {
            return null;
        }
    }

    /** Whether a server is on this phone or a private network (home, carrier, link-local): a
     *  public server's redirect may not lead there. A name that can't be looked up counts as
     *  private. (Tests replace it, to have a stand-in server count as public.) */
    static java.util.function.Predicate<String> isPrivateHost = AudioRelay::privateHost;
    static boolean privateHost(String host) {
        try {
            for (InetAddress a : InetAddress.getAllByName(host)) {
                byte[] b = a.getAddress();
                if (a.isLoopbackAddress() || a.isAnyLocalAddress() || a.isSiteLocalAddress() || a.isLinkLocalAddress()
                        || (b.length == 16 && (b[0] & 0xfe) == 0xfc)                          // fc00::/7, IPv6's home networks
                        || (b.length == 4 && (b[0] & 0xff) == 100 && (b[1] & 0xc0) == 64))   // 100.64.0.0/10, carriers'
                    return true;
            }
            return false;
        } catch (Exception e) {
            return true;
        }
    }

    static boolean allowed(URL u) {
        String h = u.getHost().toLowerCase(Locale.ROOT);
        String hp = u.getPort() > 0 ? h + ":" + u.getPort() : h;
        return ("https".equals(u.getProtocol()) || "http".equals(u.getProtocol()))
                && (h.endsWith(".p-cdn.us") || h.endsWith(".p-cdn.com") || h.endsWith(".pandora.com")
                    || extraHosts.contains(hp) || extraHosts.contains(h));
    }

    /** A song (with seeking) or cover of the phone's own music, from Android's media library. */
    private static void local(OutputStream out, String method, String path, String range) throws Exception {
        boolean art = path.startsWith("/lf-art/");
        long id;
        try { id = Long.parseLong(path.substring(art ? 8 : 4).replaceAll("[^0-9].*$", "")); }
        catch (Exception e) { out.write("HTTP/1.1 404 Not Found\r\nConnection: close\r\n\r\n".getBytes(StandardCharsets.ISO_8859_1)); return; }
        android.content.ContentResolver cr = ctx.getContentResolver();
        android.net.Uri uri = PhoneMusic.songUri(id);
        if (art) {
            byte[] jpg;
            try {
                if (android.os.Build.VERSION.SDK_INT < 29) throw new UnsupportedOperationException("covers need Android 10");
                android.graphics.Bitmap b = cr.loadThumbnail(uri, new android.util.Size(512, 512), null);
                java.io.ByteArrayOutputStream o = new java.io.ByteArrayOutputStream();
                b.compress(android.graphics.Bitmap.CompressFormat.JPEG, 88, o);
                jpg = o.toByteArray();
            } catch (Exception e) {
                // no cover: an empty (see-through) picture, not a broken-picture sign in the lists
                byte[] none = android.util.Base64.decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=", android.util.Base64.DEFAULT);
                out.write(("HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: " + none.length
                        + "\r\nCache-Control: max-age=86400\r\nAccess-Control-Allow-Origin: " + ORIGIN + "\r\nConnection: close\r\n\r\n").getBytes(StandardCharsets.ISO_8859_1));
                if (!method.equals("HEAD")) out.write(none);
                return;
            }
            out.write(("HTTP/1.1 200 OK\r\nContent-Type: image/jpeg\r\nContent-Length: " + jpg.length
                    + "\r\nCache-Control: max-age=86400\r\nAccess-Control-Allow-Origin: " + ORIGIN + "\r\nConnection: close\r\n\r\n").getBytes(StandardCharsets.ISO_8859_1));
            if (!method.equals("HEAD")) out.write(jpg);
            return;
        }
        try (android.content.res.AssetFileDescriptor fd = cr.openAssetFileDescriptor(uri, "r")) {
            if (fd == null) throw new java.io.FileNotFoundException();
            long size = fd.getLength() >= 0 ? fd.getLength() : fd.getParcelFileDescriptor().getStatSize();
            boolean partial = range != null && range.startsWith("bytes=");
            long[] fromTo = byteRange(partial ? range : null, size);
            if (fromTo == null) {
                out.write(("HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */" + size + "\r\nAccess-Control-Allow-Origin: " + ORIGIN
                        + "\r\nConnection: close\r\n\r\n").getBytes(StandardCharsets.ISO_8859_1));
                return;
            }
            long from = fromTo[0], to = fromTo[1];
            String type = cr.getType(uri);
            StringBuilder h = new StringBuilder();
            h.append(partial ? "HTTP/1.1 206 Partial Content\r\n" : "HTTP/1.1 200 OK\r\n");
            h.append("Content-Type: ").append(type == null ? "audio/mpeg" : type).append("\r\n");
            h.append("Content-Length: ").append(to - from + 1).append("\r\n");
            if (partial) h.append("Content-Range: bytes ").append(from).append('-').append(to).append('/').append(size).append("\r\n");
            h.append("Accept-Ranges: bytes\r\nAccess-Control-Allow-Origin: " + ORIGIN + "\r\nAccess-Control-Expose-Headers: Content-Length, Content-Range\r\nConnection: close\r\n\r\n");
            out.write(h.toString().getBytes(StandardCharsets.ISO_8859_1));
            if (method.equals("HEAD")) return;
            try (java.io.FileInputStream in = fd.createInputStream()) {
                in.getChannel().position(in.getChannel().position() + from);
                byte[] buf = new byte[64 * 1024];
                long left = to - from + 1;
                int n;
                while (left > 0 && (n = in.read(buf, 0, (int) Math.min(buf.length, left))) > 0) { out.write(buf, 0, n); left -= n; }
            }
        } catch (java.io.FileNotFoundException e) {
            out.write(("HTTP/1.1 404 Not Found\r\nAccess-Control-Allow-Origin: " + ORIGIN + "\r\nConnection: close\r\n\r\n").getBytes(StandardCharsets.ISO_8859_1));
        }
    }

    private static void handle(Socket s) {
        try (Socket sock = s) {
            sock.setSoTimeout(REQUEST_WAIT_MS);   // (the request, at once; then up to 30 s for the music)
            BufferedReader in = new BufferedReader(new InputStreamReader(sock.getInputStream(), StandardCharsets.ISO_8859_1));
            String first = in.readLine();
            if (first == null) return;
            String range = null, line;
            while ((line = in.readLine()) != null && !line.isEmpty()) {
                int c = line.indexOf(':');
                if (c > 0 && line.substring(0, c).trim().equalsIgnoreCase("range")) range = line.substring(c + 1).trim();
            }
            sock.setSoTimeout(30000);
            OutputStream out = sock.getOutputStream();
            String[] parts = first.split(" ");
            if (parts.length < 2) return;
            // the secret, as the address's whole first part (compared in constant time)
            String mine = "/" + SECRET + "/", asked = parts[1];
            if (asked.length() <= mine.length() || !java.security.MessageDigest.isEqual(
                    asked.substring(0, mine.length()).getBytes(StandardCharsets.ISO_8859_1), mine.getBytes(StandardCharsets.ISO_8859_1))) {
                out.write("HTTP/1.1 403 Forbidden\r\nConnection: close\r\n\r\n".getBytes(StandardCharsets.ISO_8859_1));
                return;
            }
            String path = asked.substring(mine.length() - 1);
            if (parts[0].equals("OPTIONS")) {
                out.write(("HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: " + ORIGIN + "\r\nAccess-Control-Allow-Headers: Range\r\nConnection: close\r\n\r\n").getBytes(StandardCharsets.ISO_8859_1));
                return;
            }
            if (path.startsWith("/lf/") || path.startsWith("/lf-art/")) { local(out, parts[0], path, range); return; }
            int q = path.indexOf("?u=");
            if (q < 0) { out.write("HTTP/1.1 404 Not Found\r\nConnection: close\r\n\r\n".getBytes(StandardCharsets.ISO_8859_1)); return; }
            URL target = new URL(URLDecoder.decode(path.substring(q + 3), "UTF-8"));
            if (!allowed(target)) { out.write("HTTP/1.1 403 Forbidden\r\nConnection: close\r\n\r\n".getBytes(StandardCharsets.ISO_8859_1)); return; }
            // redirects followed here, http to https too (Java won't on its own; radio stations'
            // links often move on like that): where an allowed link leads is allowed
            // (a public server's redirect into this phone or the home network: refused; your own
            //  server at home may send it elsewhere at home)
            final boolean fromPrivate = isPrivateHost.test(target.getHost());
            HttpURLConnection c;
            int code;
            for (int hop = 0; ; hop++) {
                c = (HttpURLConnection) target.openConnection();
                c.setInstanceFollowRedirects(false);
                c.setConnectTimeout(20000);
                c.setReadTimeout(30000);
                if (range != null) c.setRequestProperty("Range", range);
                code = c.getResponseCode();
                String to = code >= 300 && code < 400 ? c.getHeaderField("Location") : null;
                if (to == null || hop >= 5) break;
                URL next = new URL(target, to);
                if (!"https".equals(next.getProtocol()) && !"http".equals(next.getProtocol())) break;
                c.disconnect();
                if (!fromPrivate && !allowed(next) && isPrivateHost.test(next.getHost())) {
                    out.write("HTTP/1.1 403 Forbidden\r\nConnection: close\r\n\r\n".getBytes(StandardCharsets.ISO_8859_1));
                    return;
                }
                target = next;
            }
            StringBuilder h = new StringBuilder();
            h.append("HTTP/1.1 ").append(code).append(code == 206 ? " Partial Content" : code == 200 ? " OK" : " Error").append("\r\n");
            for (String k : new String[]{"Content-Type", "Content-Length", "Content-Range", "Accept-Ranges"}) {
                String v = c.getHeaderField(k);
                if (v != null) h.append(k).append(": ").append(v).append("\r\n");
            }
            if (c.getHeaderField("Accept-Ranges") == null) h.append("Accept-Ranges: bytes\r\n");
            h.append("Access-Control-Allow-Origin: " + ORIGIN + "\r\nAccess-Control-Expose-Headers: Content-Length, Content-Range\r\nConnection: close\r\n\r\n");
            out.write(h.toString().getBytes(StandardCharsets.ISO_8859_1));
            if (parts[0].equals("HEAD")) return;
            try (InputStream body = code >= 400 ? c.getErrorStream() : c.getInputStream()) {
                if (body == null) return;
                byte[] buf = new byte[64 * 1024];
                int n;
                while ((n = body.read(buf)) > 0) out.write(buf, 0, n);
            } finally {
                c.disconnect();
            }
        } catch (Exception ignored) {
            // (the player stopped or skipped: the connection just closes)
        }
    }
}
