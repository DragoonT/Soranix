package com.soranix.mobile;

import android.content.ContentUris;
import android.content.Context;
import android.database.Cursor;
import android.net.Uri;
import android.os.Build;
import android.provider.MediaStore;

import org.json.JSONArray;
import org.json.JSONObject;

import java.util.LinkedHashSet;
import java.util.Locale;

/**
 * The phone's own music (the Local player): Android's media library, which already knows every
 * song on the phone with its title, artist, album, length and cover. Listed in the shape the
 * desktop's local-files scan gives the page (main.js lfScanAll); the songs and covers are served
 * by the audio relay (/lf/<id>, /lf-art/<id>), as the desktop serves them from its own server.
 */
final class PhoneMusic {
    static Uri songUri(long id) { return ContentUris.withAppendedId(MediaStore.Audio.Media.EXTERNAL_CONTENT_URI, id); }

    static JSONObject list(Context ctx) throws Exception {
        String[] cols = Build.VERSION.SDK_INT >= 30
                ? new String[]{ "_id", "title", "artist", "album", "album_id", "duration", "track", "year", "_data", "mime_type", "bitrate" }
                : new String[]{ "_id", "title", "artist", "album", "album_id", "duration", "track", "year", "_data", "mime_type" };
        JSONArray tracks = new JSONArray();
        LinkedHashSet<String> folders = new LinkedHashSet<>();
        try (Cursor c = ctx.getContentResolver().query(MediaStore.Audio.Media.EXTERNAL_CONTENT_URI, cols,
                MediaStore.Audio.Media.IS_MUSIC + " != 0", null, MediaStore.Audio.Media.TITLE + " COLLATE NOCASE")) {
            while (c != null && c.moveToNext()) {
                long id = c.getLong(0);
                String path = c.isNull(8) ? "" : c.getString(8);
                String mime = c.isNull(9) ? "" : c.getString(9);
                String artist = c.isNull(2) ? "" : c.getString(2);
                if ("<unknown>".equals(artist)) artist = "";
                int dot = path.lastIndexOf('.');
                String fmt = dot > 0 ? path.substring(dot + 1).toUpperCase(Locale.ROOT) : mime.replace("audio/", "").toUpperCase(Locale.ROOT);
                int slash = path.lastIndexOf('/');
                String dir = slash > 0 ? path.substring(0, slash) : "";
                // the folder it's in, at the top of the phone's storage (Music, Download...)
                String[] parts = dir.split("/");
                String top = parts.length >= 5 ? String.join("/", java.util.Arrays.copyOfRange(parts, 0, 5)) : dir;
                if (!top.isEmpty()) folders.add(top);
                int track = c.isNull(6) ? 0 : c.getInt(6) % 1000;   // (Android adds the disc as thousands)
                JSONObject t = new JSONObject();
                t.put("id", String.valueOf(id));
                t.put("path", path);
                t.put("dir", dir);
                t.put("title", c.isNull(1) ? "" : c.getString(1));
                t.put("artist", artist);
                t.put("album", c.isNull(3) ? "" : c.getString(3));
                t.put("dur", c.isNull(5) ? 0 : c.getLong(5));
                t.put("track", track);
                t.put("year", c.isNull(7) ? 0 : c.getInt(7));
                t.put("fmt", fmt);
                t.put("kbps", cols.length > 10 && !c.isNull(10) ? c.getInt(10) / 1000 : 0);
                t.put("playable", true);
                t.put("hasCover", !c.isNull(4) && c.getLong(4) > 0);
                tracks.put(t);
            }
        }
        JSONObject r = new JSONObject();
        r.put("folders", new JSONArray(folders));
        r.put("tracks", tracks);
        r.put("dlFolder", "");
        return r;
    }
}
