package com.soranix.mobile;

import static org.junit.Assert.*;

import android.content.ContentProvider;
import android.content.ContentValues;
import android.database.Cursor;
import android.net.Uri;
import android.os.ParcelFileDescriptor;
import android.provider.MediaStore;

import androidx.test.core.app.ApplicationProvider;

import org.junit.Before;
import org.junit.BeforeClass;
import org.junit.Test;
import org.junit.runner.RunWith;
import org.robolectric.Robolectric;
import org.robolectric.RobolectricTestRunner;
import org.robolectric.annotation.Config;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileNotFoundException;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.net.Socket;
import java.nio.charset.StandardCharsets;
import java.util.LinkedHashMap;
import java.util.Locale;
import java.util.Map;

/** The relay serving the phone's own songs and covers (/lf/<id>, /lf-art/<id>), from its library. */
@RunWith(RobolectricTestRunner.class)
@Config(sdk = 34)
public class AudioRelayPhoneMusicTest {
    static File song;
    static byte[] bytes;

    /** The phone's media library: song 41 is a real file; any other isn't there. */
    public static class Media extends ContentProvider {
        @Override public boolean onCreate() { return true; }
        @Override public ParcelFileDescriptor openFile(Uri uri, String mode) throws FileNotFoundException {
            if (!uri.getLastPathSegment().equals("41")) throw new FileNotFoundException(uri.toString());
            return ParcelFileDescriptor.open(song, ParcelFileDescriptor.MODE_READ_ONLY);
        }
        @Override public String getType(Uri uri) { return "audio/mpeg"; }
        @Override public Cursor query(Uri u, String[] c, String w, String[] a, String o) { return null; }
        @Override public Uri insert(Uri uri, ContentValues v) { return null; }
        @Override public int delete(Uri uri, String w, String[] a) { return 0; }
        @Override public int update(Uri uri, ContentValues v, String w, String[] a) { return 0; }
    }

    @BeforeClass public static void aSong() throws Exception {
        bytes = new byte[5000];
        for (int i = 0; i < bytes.length; i++) bytes[i] = (byte) (i % 251);
        song = File.createTempFile("song", ".mp3");
        song.deleteOnExit();
        try (FileOutputStream o = new FileOutputStream(song)) { o.write(bytes); }
    }

    int port;

    @Before public void setUp() throws Exception {
        Robolectric.setupContentProvider(Media.class, MediaStore.AUTHORITY);
        AudioRelay.ctx = ApplicationProvider.getApplicationContext();
        port = AudioRelay.start();
    }

    static final class Answer { int code; final Map<String, String> h = new LinkedHashMap<>(); byte[] body = new byte[0]; }

    Answer ask(String method, String path, String... headers) throws Exception {
        try (Socket s = new Socket("127.0.0.1", port)) {
            s.setSoTimeout(10000);
            StringBuilder req = new StringBuilder(method + " /" + AudioRelay.SECRET + path + " HTTP/1.1\r\nHost: x\r\n");
            for (String h : headers) req.append(h).append("\r\n");
            s.getOutputStream().write(req.append("\r\n").toString().getBytes(StandardCharsets.ISO_8859_1));
            ByteArrayOutputStream all = new ByteArrayOutputStream();
            InputStream in = s.getInputStream();
            byte[] buf = new byte[8192]; int n;
            while ((n = in.read(buf)) > 0) all.write(buf, 0, n);
            byte[] raw = all.toByteArray();
            String text = new String(raw, StandardCharsets.ISO_8859_1);
            int end = text.indexOf("\r\n\r\n");
            Answer a = new Answer();
            String[] lines = text.substring(0, end).split("\r\n");
            a.code = Integer.parseInt(lines[0].split(" ")[1]);
            for (int i = 1; i < lines.length; i++) { int c = lines[i].indexOf(':'); a.h.put(lines[i].substring(0, c).trim().toLowerCase(Locale.ROOT), lines[i].substring(c + 1).trim()); }
            a.body = java.util.Arrays.copyOfRange(raw, end + 4, raw.length);
            return a;
        }
    }

    @Test public void aWholeSong() throws Exception {
        Answer a = ask("GET", "/lf/41");
        assertEquals(200, a.code);
        assertEquals("audio/mpeg", a.h.get("content-type"));
        assertEquals("5000", a.h.get("content-length"));
        assertEquals("bytes", a.h.get("accept-ranges"));
        assertEquals("only Soranix's page may read it", AudioRelay.ORIGIN, a.h.get("access-control-allow-origin"));
        assertArrayEquals(bytes, a.body);
    }

    @Test public void seekingInIt() throws Exception {
        Answer a = ask("GET", "/lf/41", "Range: bytes=100-199");
        assertEquals(206, a.code);
        assertEquals("bytes 100-199/5000", a.h.get("content-range"));
        assertArrayEquals(java.util.Arrays.copyOfRange(bytes, 100, 200), a.body);
    }

    @Test public void itsLastBytes() throws Exception {
        Answer a = ask("GET", "/lf/41", "Range: bytes=-50");
        assertEquals(206, a.code);
        assertEquals("bytes 4950-4999/5000", a.h.get("content-range"));
        assertArrayEquals(java.util.Arrays.copyOfRange(bytes, 4950, 5000), a.body);
    }

    @Test public void pastItsEnd() throws Exception {
        Answer a = ask("GET", "/lf/41", "Range: bytes=5000-");
        assertEquals(416, a.code);
        assertEquals("bytes */5000", a.h.get("content-range"));
    }

    @Test public void headGivesItsSizeOnly() throws Exception {
        Answer a = ask("HEAD", "/lf/41");
        assertEquals(200, a.code);
        assertEquals("5000", a.h.get("content-length"));
        assertEquals(0, a.body.length);
    }

    @Test public void aSongThatIsntThere() throws Exception {
        assertEquals(404, ask("GET", "/lf/42").code);
        assertEquals("not a song's number", 404, ask("GET", "/lf/abc").code);
    }

    @Test public void aCoverOrAnEmptyPicture() throws Exception {
        Answer a = ask("GET", "/lf-art/41");
        assertEquals(200, a.code);
        assertTrue(a.h.get("content-type"), a.h.get("content-type").startsWith("image/"));
        assertEquals("max-age=86400", a.h.get("cache-control"));
        assertTrue(a.body.length > 0);
        Answer head = ask("HEAD", "/lf-art/42");
        assertEquals(200, head.code);
        assertEquals(0, head.body.length);
    }
}
