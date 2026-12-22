package com.soranix.mobile;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Context;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.os.Build;
import android.os.Handler;
import android.os.IBinder;
import android.os.Looper;
import android.support.v4.media.MediaMetadataCompat;
import android.support.v4.media.session.MediaSessionCompat;
import android.support.v4.media.session.PlaybackStateCompat;

import androidx.core.app.NotificationCompat;
import androidx.media.app.NotificationCompat.MediaStyle;

import java.io.InputStream;
import java.net.HttpURLConnection;
import java.net.URL;

/**
 * Soranix keeps playing with the screen off or another app open: while something plays, this
 * service holds Android's "media playback" place (so Android doesn't stop the app), and shows
 * the song on the lock screen and in the notifications, with back / play-pause / next. Those
 * buttons, and headphone and Bluetooth (car) buttons, go to the player in the page
 * (SoranixNative's "media" event). Paused: the notification stays, and can be swiped away.
 */
public class PlaybackService extends Service {
    static final String CHANNEL = "playback";
    static final int NOTE_ID = 1;
    static MediaSessionCompat session;
    static Listener listener;

    interface Listener { void onAction(String action, long seekMs); }

    // what the page last told (PlaybackService.update)
    private static String title = "", artist = "", album = "", artUrl = "";
    private static boolean playing = false;
    private static long posMs = 0, durMs = 0;
    private static Bitmap art;
    private static String artFor = "";

    /** The lock screen's, the notification's, headphone and Bluetooth buttons: to the page. */
    static final MediaSessionCompat.Callback BUTTONS = new MediaSessionCompat.Callback() {
        @Override public void onPlay() { send("play", 0); }
        @Override public void onPause() { send("pause", 0); }
        @Override public void onStop() { send("stop", 0); }
        @Override public void onSkipToNext() { send("nexttrack", 0); }
        @Override public void onSkipToPrevious() { send("previoustrack", 0); }
        @Override public void onSeekTo(long pos) { send("seekto", pos); }
    };

    static void ensureSession(Context ctx) {
        if (session != null) return;
        session = new MediaSessionCompat(ctx.getApplicationContext(), "Soranix");
        session.setCallback(BUTTONS);
        // (the buttons the session answers are the ones its state offers: with none set, Android's
        //  own handling drops every press, a "play" from the car after the app had been closed among them)
        session.setPlaybackState(state());
        session.setActive(true);
    }

    /** What the lock screen shows: the song (a radio station has no length: -1). */
    static MediaMetadataCompat metadata() {
        return new MediaMetadataCompat.Builder()
                .putString(MediaMetadataCompat.METADATA_KEY_TITLE, title)
                .putString(MediaMetadataCompat.METADATA_KEY_ARTIST, artist)
                .putString(MediaMetadataCompat.METADATA_KEY_ALBUM, album)
                .putLong(MediaMetadataCompat.METADATA_KEY_DURATION, durMs > 0 ? durMs : -1)
                .putBitmap(MediaMetadataCompat.METADATA_KEY_ALBUM_ART, artFor.equals(artUrl) ? art : null)
                .build();
    }

    /** Playing or paused, where, and the buttons it offers. */
    static PlaybackStateCompat state() {
        return new PlaybackStateCompat.Builder()
                .setActions(PlaybackStateCompat.ACTION_PLAY | PlaybackStateCompat.ACTION_PAUSE | PlaybackStateCompat.ACTION_PLAY_PAUSE
                        | PlaybackStateCompat.ACTION_SKIP_TO_NEXT | PlaybackStateCompat.ACTION_SKIP_TO_PREVIOUS
                        | PlaybackStateCompat.ACTION_STOP | PlaybackStateCompat.ACTION_SEEK_TO)
                .setState(playing ? PlaybackStateCompat.STATE_PLAYING : PlaybackStateCompat.STATE_PAUSED, posMs, playing ? 1f : 0f)
                .build();
    }

    private static void send(String action, long ms) {
        Listener l = listener;
        if (l != null) new Handler(Looper.getMainLooper()).post(() -> l.onAction(action, ms));
    }

    /** From the page: the song and whether it plays. Starts the service when something plays. */
    static void update(Context ctx, String t, String a, String al, String artUrl0, boolean isPlaying, long pos, long dur) {
        ensureSession(ctx);
        title = t; artist = a; album = al; playing = isPlaying; posMs = pos; durMs = dur;
        if (!artUrl0.equals(artUrl)) { artUrl = artUrl0; fetchArt(ctx); }
        session.setMetadata(metadata());
        session.setPlaybackState(state());
        PlaybackService me = instance;
        if (me != null) { me.refresh(); return; }   // (running: only its notification changes)
        if (!playing) return;                        // (nothing running and nothing playing: nothing to show)
        Intent i = new Intent(ctx, PlaybackService.class);
        if (Build.VERSION.SDK_INT >= 26) ctx.startForegroundService(i); else ctx.startService(i);
    }

    /** From the page: nothing to play any more (signed out, list cleared). */
    static void clear(Context ctx) {
        playing = false; title = "";
        PlaybackService me = instance;
        if (me != null) me.finish();
    }

    private static void fetchArt(Context ctx) {
        final String want = artUrl;
        if (want.isEmpty() || !want.startsWith("https://")) { art = null; artFor = want; return; }
        new Thread(() -> {
            try {
                HttpURLConnection c = (HttpURLConnection) new URL(want).openConnection();
                c.setConnectTimeout(10000); c.setReadTimeout(15000);
                try (InputStream in = c.getInputStream()) {
                    Bitmap b = BitmapFactory.decodeStream(in);
                    if (b != null && b.getWidth() > 512) b = Bitmap.createScaledBitmap(b, 512, 512 * b.getHeight() / b.getWidth(), true);
                    if (want.equals(artUrl)) {
                        art = b; artFor = want;
                        new Handler(Looper.getMainLooper()).post(() -> update(ctx, title, artist, album, artUrl, playing, posMs, durMs));
                    }
                }
            } catch (Exception ignored) { }
        }, "art").start();
    }

    static PlaybackService instance;
    // paused this long: Soranix lets go of Android's playback place (the notification can then
    // be swiped away, and Android may close the app when it needs the memory)
    private static final long LET_GO_MS = 10 * 60 * 1000;
    // started by a button with nothing to show yet: the page is loading, and has this long to say
    // what plays (the service lets go at once if there is nothing, as a notification for nothing)
    private static final long STARTUP_MS = 30 * 1000;
    private final Handler later = new Handler(Looper.getMainLooper());
    private final Runnable letGo = this::finish;

    @Override public IBinder onBind(Intent intent) { return null; }

    // A media button (headphones, the car, the lock screen) can start this service in a process that
    // has just begun, with no screen and no page: the page is made here, so the button has someone
    // to be told (it waits for the page to listen: PageBridge.emitOrKeep)
    @Override public void onCreate() { super.onCreate(); instance = this; PageHost.get(this); }

    @Override public void onDestroy() { later.removeCallbacks(letGo); if (instance == this) instance = null; super.onDestroy(); }

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        ensureSession(this);
        // a headphone / Bluetooth / notification button: to the session's callback above
        if (intent != null && Intent.ACTION_MEDIA_BUTTON.equals(intent.getAction()))
            androidx.media.session.MediaButtonReceiver.handleIntent(session, intent);
        // (every start, playing or not, has to show its notification right away)
        Notification n = build();
        if (Build.VERSION.SDK_INT >= 29) startForeground(NOTE_ID, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK);
        else startForeground(NOTE_ID, n);
        refresh();
        return START_NOT_STICKY;
    }

    /** The notification shows what plays now; paused, the service lets go after a while. */
    void refresh() {
        ((NotificationManager) getSystemService(NOTIFICATION_SERVICE)).notify(NOTE_ID, build());
        later.removeCallbacks(letGo);
        if (!playing) later.postDelayed(letGo, title.isEmpty() ? STARTUP_MS : LET_GO_MS);
    }

    void finish() {
        later.removeCallbacks(letGo);
        if (Build.VERSION.SDK_INT >= 24) stopForeground(title.isEmpty() ? STOP_FOREGROUND_REMOVE : STOP_FOREGROUND_DETACH);
        else stopForeground(title.isEmpty());
        if (!title.isEmpty()) {   // (the paused song stays in the notifications, swipeable)
            Notification n = build();
            n.flags &= ~(Notification.FLAG_ONGOING_EVENT | Notification.FLAG_NO_CLEAR);
            ((NotificationManager) getSystemService(NOTIFICATION_SERVICE)).notify(NOTE_ID, n);
        }
        stopSelf();
    }

    private Notification build() {
        NotificationManager nm = (NotificationManager) getSystemService(NOTIFICATION_SERVICE);
        if (Build.VERSION.SDK_INT >= 26 && nm.getNotificationChannel(CHANNEL) == null) {
            NotificationChannel ch = new NotificationChannel(CHANNEL, "Playing now", NotificationManager.IMPORTANCE_LOW);
            ch.setShowBadge(false);
            nm.createNotificationChannel(ch);
        }
        int pf = PendingIntent.FLAG_UPDATE_CURRENT | (Build.VERSION.SDK_INT >= 23 ? PendingIntent.FLAG_IMMUTABLE : 0);
        Intent open = new Intent(this, MainActivity.class).setFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP);
        PendingIntent openPi = PendingIntent.getActivity(this, 0, open, pf);
        NotificationCompat.Builder b = new NotificationCompat.Builder(this, CHANNEL)
                .setSmallIcon(R.drawable.ic_stat_soranix)
                .setContentTitle(title)
                .setContentText(artist)
                .setSubText(album)
                .setLargeIcon(artFor.equals(artUrl) ? art : null)
                .setContentIntent(openPi)
                .setDeleteIntent(androidx.media.session.MediaButtonReceiver.buildMediaButtonPendingIntent(this, PlaybackStateCompat.ACTION_STOP))
                .setVisibility(NotificationCompat.VISIBILITY_PUBLIC)
                .setOnlyAlertOnce(true)
                .setOngoing(true)
                .addAction(android.R.drawable.ic_media_previous, "Back",
                        androidx.media.session.MediaButtonReceiver.buildMediaButtonPendingIntent(this, PlaybackStateCompat.ACTION_SKIP_TO_PREVIOUS))
                .addAction(playing ? android.R.drawable.ic_media_pause : android.R.drawable.ic_media_play, playing ? "Pause" : "Play",
                        androidx.media.session.MediaButtonReceiver.buildMediaButtonPendingIntent(this, PlaybackStateCompat.ACTION_PLAY_PAUSE))
                .addAction(android.R.drawable.ic_media_next, "Next",
                        androidx.media.session.MediaButtonReceiver.buildMediaButtonPendingIntent(this, PlaybackStateCompat.ACTION_SKIP_TO_NEXT))
                .setStyle(new MediaStyle().setMediaSession(session.getSessionToken()).setShowActionsInCompactView(0, 1, 2));
        return b.build();
    }
}
