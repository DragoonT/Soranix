package com.soranix.mobile;

import static org.junit.Assert.*;

import android.content.ContentProvider;
import android.content.ContentValues;
import android.content.Context;
import android.database.Cursor;
import android.database.MatrixCursor;
import android.net.Uri;
import android.provider.MediaStore;

import androidx.test.core.app.ApplicationProvider;

import org.json.JSONArray;
import org.json.JSONObject;
import org.junit.Before;
import org.junit.Test;
import org.junit.runner.RunWith;
import org.robolectric.Robolectric;
import org.robolectric.RobolectricTestRunner;
import org.robolectric.annotation.Config;

import java.util.ArrayList;
import java.util.List;

/** PhoneMusic: the phone's music library, in the shape the Local player gets on the desktop. */
@RunWith(RobolectricTestRunner.class)
@Config(sdk = 34)
public class PhoneMusicTest {

    /** Android's media library, with the songs a test puts in it; what it was asked, kept. */
    public static class Media extends ContentProvider {
        static final List<Object[]> songs = new ArrayList<>();
        static String[] askedCols; static String askedWhere, askedOrder;
        @Override public boolean onCreate() { return true; }
        @Override public Cursor query(Uri uri, String[] cols, String where, String[] args, String order) {
            askedCols = cols; askedWhere = where; askedOrder = order;
            MatrixCursor c = new MatrixCursor(cols);
            for (Object[] s : songs) c.addRow(java.util.Arrays.copyOf(s, cols.length));
            return c;
        }
        @Override public String getType(Uri uri) { return null; }
        @Override public Uri insert(Uri uri, ContentValues v) { return null; }
        @Override public int delete(Uri uri, String w, String[] a) { return 0; }
        @Override public int update(Uri uri, ContentValues v, String w, String[] a) { return 0; }
    }

    // _id, title, artist, album, album_id, duration, track, year, _data, mime_type, bitrate
    static Object[] song(long id, String title, String artist, String album, long albumId, long ms, int track, int year, String path, String mime, Integer bps) {
        return new Object[]{ id, title, artist, album, albumId, ms, track, year, path, mime, bps };
    }

    Context ctx;

    @Before public void setUp() {
        Media.songs.clear();
        Robolectric.setupContentProvider(Media.class, MediaStore.AUTHORITY);
        ctx = ApplicationProvider.getApplicationContext();
    }

    @Test public void everySongWithWhatTheLocalPlayerShows() throws Exception {
        Media.songs.add(song(41, "Feeling Good", "Nina Simone", "I Put a Spell on You", 7, 177000, 1005, 1965, "/storage/emulated/0/Music/Nina/feeling.flac", "audio/flac", 905000));
        JSONObject r = PhoneMusic.list(ctx);
        JSONObject t = r.getJSONArray("tracks").getJSONObject(0);
        assertEquals("41", t.getString("id"));
        assertEquals("Feeling Good", t.getString("title"));
        assertEquals("Nina Simone", t.getString("artist"));
        assertEquals("I Put a Spell on You", t.getString("album"));
        assertEquals(177000, t.getLong("dur"));
        assertEquals("the disc (thousands) left out", 5, t.getInt("track"));
        assertEquals(1965, t.getInt("year"));
        assertEquals("FLAC", t.getString("fmt"));
        assertEquals(905, t.getInt("kbps"));
        assertEquals("/storage/emulated/0/Music/Nina", t.getString("dir"));
        assertTrue(t.getBoolean("hasCover"));
        assertTrue(t.getBoolean("playable"));
        assertEquals("", r.getString("dlFolder"));
    }

    @Test public void onlyMusicInTitleOrder() throws Exception {
        PhoneMusic.list(ctx);
        assertEquals(MediaStore.Audio.Media.IS_MUSIC + " != 0", Media.askedWhere);
        assertEquals(MediaStore.Audio.Media.TITLE + " COLLATE NOCASE", Media.askedOrder);
    }

    @Test public void theFoldersAtTheTopOfTheStorageOnce() throws Exception {
        Media.songs.add(song(1, "A", "x", "y", 0, 1, 1, 0, "/storage/emulated/0/Music/Band/One/a.mp3", "audio/mpeg", 0));
        Media.songs.add(song(2, "B", "x", "y", 0, 1, 1, 0, "/storage/emulated/0/Music/Other/b.mp3", "audio/mpeg", 0));
        Media.songs.add(song(3, "C", "x", "y", 0, 1, 1, 0, "/storage/emulated/0/Download/c.mp3", "audio/mpeg", 0));
        JSONArray f = PhoneMusic.list(ctx).getJSONArray("folders");
        assertEquals(2, f.length());
        assertEquals("/storage/emulated/0/Music", f.getString(0));
        assertEquals("/storage/emulated/0/Download", f.getString(1));
    }

    @Test public void unknownsAndMissingDetailsAreLeftEmpty() throws Exception {
        Media.songs.add(song(5, null, "<unknown>", null, 0, 0, 0, 0, null, "audio/ogg", null));
        JSONObject t = PhoneMusic.list(ctx).getJSONArray("tracks").getJSONObject(0);
        assertEquals("", t.getString("title"));
        assertEquals("Android's <unknown> is no artist", "", t.getString("artist"));
        assertEquals("", t.getString("album"));
        assertEquals("the type from its kind when there's no file name", "OGG", t.getString("fmt"));
        assertEquals(0, t.getInt("kbps"));
        assertFalse(t.getBoolean("hasCover"));
    }

    @Test public void aSongsAddressInTheLibrary() {
        assertEquals("content://media/external/audio/media/41", PhoneMusic.songUri(41).toString());
    }
}
