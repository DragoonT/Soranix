package com.soranix.mobile;

import static org.junit.Assert.*;

import org.junit.Test;

import java.io.BufferedReader;
import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.InputStreamReader;
import java.io.OutputStream;
import java.net.InetAddress;
import java.net.ServerSocket;
import java.net.Socket;
import java.nio.charset.StandardCharsets;
import java.util.function.Function;

/** IcyTitle: the song on air, read from a station's stream. */
public class IcyTitleTest {

    // a stream: `every` bytes of sound, then a title block (its length / 16, then the text)
    static byte[] stream(int every, String meta, java.nio.charset.Charset cs) throws Exception {
        ByteArrayOutputStream o = new ByteArrayOutputStream();
        o.write(new byte[every]);
        byte[] m = meta.getBytes(cs);
        int blocks = (m.length + 15) / 16;
        o.write(blocks);
        o.write(m);
        o.write(new byte[blocks * 16 - m.length]);
        o.write(new byte[every]);   // (and the stream goes on)
        return o.toByteArray();
    }

    @Test public void theTitleAfterTheFirstStretchOfSound() throws Exception {
        assertEquals("Daft Punk - One More Time",
                IcyTitle.parse(new ByteArrayInputStream(stream(8192, "StreamTitle='Daft Punk - One More Time';StreamUrl='';", StandardCharsets.UTF_8)), 8192));
    }

    @Test public void lettersBeyondAsciiInUtf8OrLatin1() throws Exception {
        assertEquals("Björk - Jóga", IcyTitle.parse(new ByteArrayInputStream(stream(100, "StreamTitle='Björk - Jóga';", StandardCharsets.UTF_8)), 100));
        assertEquals("Björk - Jóga", IcyTitle.parse(new ByteArrayInputStream(stream(100, "StreamTitle='Björk - Jóga';", StandardCharsets.ISO_8859_1)), 100));
    }

    @Test public void aQuoteInsideTheTitle() throws Exception {
        assertEquals("Guns N' Roses - Patience", IcyTitle.parse(new ByteArrayInputStream(stream(16, "StreamTitle='Guns N' Roses - Patience';", StandardCharsets.UTF_8)), 16));
    }

    @Test public void noTitleBlockOrAnEmptyOne() throws Exception {
        assertEquals("", IcyTitle.parse(new ByteArrayInputStream(new byte[100]), 50));     // (length 0: nothing this time)
        assertEquals("", IcyTitle.parse(new ByteArrayInputStream(new byte[30]), 50));      // (the stream ended first)
        assertEquals("", IcyTitle.parse(new ByteArrayInputStream(stream(10, "StreamUrl='x';", StandardCharsets.UTF_8)), 10));
        assertEquals("", IcyTitle.parse(new ByteArrayInputStream(new byte[10]), 0));
    }

    // ---- a stand-in radio station
    static int station(Function<String, byte[]> answer) throws Exception {
        ServerSocket server = new ServerSocket(0, 4, InetAddress.getByName("127.0.0.1"));
        Thread t = new Thread(() -> {
            for (int i = 0; i < 4; i++) {
                try (Socket s = server.accept()) {
                    BufferedReader in = new BufferedReader(new InputStreamReader(s.getInputStream(), StandardCharsets.ISO_8859_1));
                    String first = in.readLine(), line, icy = "", ua = "";
                    while ((line = in.readLine()) != null && !line.isEmpty()) {
                        if (line.toLowerCase().startsWith("icy-metadata:")) icy = line;
                        if (line.toLowerCase().startsWith("user-agent:")) ua = line.substring(11).trim();
                    }
                    OutputStream out = s.getOutputStream();
                    out.write(answer.apply(first.split(" ")[1] + (icy.isEmpty() ? "" : " icy") + " ua=" + ua));
                    out.flush();
                } catch (Exception e) { return; }
            }
        });
        t.setDaemon(true);
        t.start();
        return server.getLocalPort();
    }

    static byte[] icyAnswer(int every, String title) {
        try {
            byte[] body = stream(every, "StreamTitle='" + title + "';", StandardCharsets.UTF_8);
            ByteArrayOutputStream o = new ByteArrayOutputStream();
            o.write(("HTTP/1.0 200 OK\r\nContent-Type: audio/mpeg\r\nicy-metaint: " + every + "\r\n\r\n").getBytes(StandardCharsets.ISO_8859_1));
            o.write(body);
            return o.toByteArray();
        } catch (Exception e) { throw new RuntimeException(e); }
    }

    @Test public void fromAStation() throws Exception {
        int port = station(asked -> asked.contains(" icy") ? icyAnswer(4096, "Nina Simone - Feeling Good") : "HTTP/1.0 400 Bad\r\n\r\n".getBytes());
        assertEquals("Nina Simone - Feeling Good", IcyTitle.read("http://127.0.0.1:" + port + "/live", 5000));
    }

    @Test public void aStationThatMovedOn() throws Exception {
        int port = station(asked -> asked.startsWith("/old")
                ? "HTTP/1.0 302 Found\r\nLocation: /new\r\n\r\n".getBytes() : icyAnswer(64, "Moved - Here"));
        assertEquals("Moved - Here", IcyTitle.read("http://127.0.0.1:" + port + "/old", 5000));
    }

    @Test public void aStationWithoutTitles() throws Exception {
        int port = station(asked -> "HTTP/1.0 200 OK\r\nContent-Type: audio/mpeg\r\n\r\nsoundsoundsound".getBytes());
        assertEquals("", IcyTitle.read("http://127.0.0.1:" + port + "/live", 5000));
    }

    /** Some stations (StreamTheWorld's: .977 Smooth Jazz) leave the titles out for Android's own
     *  name (Dalvik/...): Soranix names itself, as the desktop does. */
    @Test public void namesItselfAsSoranix() throws Exception {
        int port = station(asked -> icyAnswer(64, asked.contains("ua=Soranix/") ? "Fourplay - 3rd Degree" : ""));
        assertEquals("Fourplay - 3rd Degree", IcyTitle.read("http://127.0.0.1:" + port + "/live", 5000));
        assertTrue(IcyTitle.UA, IcyTitle.UA.matches("Soranix/\\d+\\.\\d+\\.\\d+ \\(https://github\\.com/mixooo/Soranix\\)"));
    }

    @Test public void onlyWebAddresses() throws Exception {
        assertEquals("", IcyTitle.read("file:///etc/hosts", 1000));
    }
}
