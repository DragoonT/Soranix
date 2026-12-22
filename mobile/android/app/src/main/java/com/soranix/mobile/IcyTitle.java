package com.soranix.mobile;

import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.nio.ByteBuffer;
import java.nio.charset.CharacterCodingException;
import java.nio.charset.CodingErrorAction;
import java.nio.charset.StandardCharsets;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/**
 * The song a radio station is playing, from its stream (ICY metadata: most music stations send
 * "Artist - Title" in it): asked with "Icy-MetaData: 1", the stream is read up to its first
 * title block, then let go. For Radio (radio-main.js's nowPlaying): the page can't read a live
 * stream a little at a time (its requests, made by Android, wait for the whole answer).
 */
final class IcyTitle {
    /** The name it asks with (some stations send no titles to Android's own, Dalvik/...). */
    static final String UA = "Soranix/" + BuildConfig.VERSION_NAME + " (https://github.com/mixooo/Soranix)";
    private static final Pattern TITLE = Pattern.compile("StreamTitle='(.*?)';", Pattern.DOTALL);

    /** The title, or "" (none in this stream, or it couldn't be read in time). */
    static String read(String address, int timeoutMs) throws IOException {
        URL url = new URL(address);
        for (int hop = 0; hop <= 5; hop++) {
            if (!"http".equals(url.getProtocol()) && !"https".equals(url.getProtocol())) return "";
            HttpURLConnection c = (HttpURLConnection) url.openConnection();
            try {
                c.setInstanceFollowRedirects(false);
                c.setConnectTimeout(timeoutMs);
                c.setReadTimeout(timeoutMs);
                c.setRequestProperty("Icy-MetaData", "1");
                c.setRequestProperty("User-Agent", UA);
                int code = c.getResponseCode();
                String to = code >= 300 && code < 400 ? c.getHeaderField("Location") : null;
                if (to != null) { url = new URL(url, to); continue; }
                if (code != 200) return "";
                int every;
                try { every = Integer.parseInt(String.valueOf(c.getHeaderField("icy-metaint")).trim()); }
                catch (NumberFormatException e) { return ""; }
                try (InputStream in = c.getInputStream()) { return parse(in, every); }
            } finally {
                c.disconnect();
            }
        }
        return "";
    }

    /** The title in a stream with a title block every `every` bytes of sound. */
    static String parse(InputStream in, int every) throws IOException {
        if (every <= 0 || every > 256000) return "";
        long left = every;
        while (left > 0) {
            long n = in.skip(left);
            if (n <= 0) { if (in.read() < 0) return ""; n = 1; }
            left -= n;
        }
        int blocks = in.read();
        if (blocks <= 0) return "";
        byte[] meta = new byte[blocks * 16];
        int at = 0;
        while (at < meta.length) {
            int n = in.read(meta, at, meta.length - at);
            if (n < 0) return "";
            at += n;
        }
        Matcher m = TITLE.matcher(text(meta).replaceAll("\0+$", ""));
        return m.find() ? m.group(1).trim() : "";
    }

    // (UTF-8, as most send; older servers send Latin-1, which isn't valid UTF-8)
    private static String text(byte[] b) {
        try {
            return StandardCharsets.UTF_8.newDecoder().onMalformedInput(CodingErrorAction.REPORT)
                    .onUnmappableCharacter(CodingErrorAction.REPORT).decode(ByteBuffer.wrap(b)).toString();
        } catch (CharacterCodingException e) {
            return new String(b, StandardCharsets.ISO_8859_1);
        }
    }
}
