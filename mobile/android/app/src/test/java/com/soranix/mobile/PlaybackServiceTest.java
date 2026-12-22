package com.soranix.mobile;

import static org.junit.Assert.*;
import static org.robolectric.Shadows.shadowOf;

import android.app.Application;
import android.app.Notification;
import android.content.Intent;
import android.os.Looper;
import android.support.v4.media.MediaMetadataCompat;
import android.support.v4.media.session.PlaybackStateCompat;

import androidx.test.core.app.ApplicationProvider;

import org.junit.After;
import org.junit.Before;
import org.junit.Test;
import org.junit.runner.RunWith;
import org.robolectric.Robolectric;
import org.robolectric.RobolectricTestRunner;
import org.robolectric.android.controller.ServiceController;
import org.robolectric.annotation.Config;
import org.robolectric.shadows.ShadowService;

import java.time.Duration;
import java.util.ArrayList;
import java.util.List;

/** PlaybackService: the lock screen and notification, their buttons, and keeping the music going. */
@RunWith(RobolectricTestRunner.class)
@Config(sdk = 34)
public class PlaybackServiceTest {
    Application app;
    final List<String> heard = new ArrayList<>();

    @Before public void setUp() {
        app = ApplicationProvider.getApplicationContext();
        PlaybackService.session = null; PlaybackService.instance = null;
        PlaybackService.listener = (action, ms) -> heard.add(action + (ms != 0 ? ":" + ms : ""));
    }
    @After public void tearDown() { PageHost.forgetForTests(); if (PlaybackService.session != null) PlaybackService.session.release(); PlaybackService.session = null; PlaybackService.instance = null; }

    void idle() { shadowOf(Looper.getMainLooper()).idle(); }

    @Test public void somethingPlayingStartsTheServiceForTheLockScreen() {
        PlaybackService.update(app, "Feeling Good", "Nina Simone", "I Put a Spell on You", "", true, 12000, 177000);
        Intent started = shadowOf(app).getNextStartedService();
        assertNotNull("the playback service, so Android keeps the app going", started);
        assertEquals(PlaybackService.class.getName(), started.getComponent().getClassName());
    }

    @Test public void nothingPlayingStartsNothing() {
        PlaybackService.update(app, "Feeling Good", "Nina Simone", "", "", false, 0, 177000);
        assertNull(shadowOf(app).getNextStartedService());
    }

    @Test public void theSongOnTheLockScreen() {
        PlaybackService.update(app, "Feeling Good", "Nina Simone", "I Put a Spell on You", "", true, 12000, 177000);
        MediaMetadataCompat m = PlaybackService.metadata();
        assertEquals("Feeling Good", m.getString(MediaMetadataCompat.METADATA_KEY_TITLE));
        assertEquals("Nina Simone", m.getString(MediaMetadataCompat.METADATA_KEY_ARTIST));
        assertEquals("I Put a Spell on You", m.getString(MediaMetadataCompat.METADATA_KEY_ALBUM));
        assertEquals(177000, m.getLong(MediaMetadataCompat.METADATA_KEY_DURATION));
        PlaybackStateCompat st = PlaybackService.state();
        assertEquals(PlaybackStateCompat.STATE_PLAYING, st.getState());
        assertEquals(12000, st.getPosition());
        assertTrue("seeking from the lock screen", (st.getActions() & PlaybackStateCompat.ACTION_SEEK_TO) != 0);
    }

    @Test public void aRadioStationHasNoLength() {
        PlaybackService.update(app, "Jazz FM", "", "", "", true, 0, 0);
        assertEquals(-1, PlaybackService.metadata().getLong(MediaMetadataCompat.METADATA_KEY_DURATION));
    }

    @Test public void pausedShowsPaused() {
        PlaybackService.update(app, "A", "B", "", "", false, 5000, 9000);
        assertEquals(PlaybackStateCompat.STATE_PAUSED, PlaybackService.state().getState());
    }

    @Test public void theLockScreensButtonsReachThePlayer() {
        PlaybackService.update(app, "A", "B", "", "", true, 0, 9000);
        PlaybackService.BUTTONS.onPause(); PlaybackService.BUTTONS.onPlay(); PlaybackService.BUTTONS.onSkipToNext();
        PlaybackService.BUTTONS.onSkipToPrevious(); PlaybackService.BUTTONS.onSeekTo(61500); PlaybackService.BUTTONS.onStop();
        idle();
        assertEquals(List.of("pause", "play", "nexttrack", "previoustrack", "seekto:61500", "stop"), heard);
    }

    ServiceController<PlaybackService> running(boolean playing, String title) {
        PlaybackService.update(app, title, "Nina Simone", "Album", "", playing, 0, 9000);
        ServiceController<PlaybackService> s = Robolectric.buildService(PlaybackService.class).create().startCommand(0, 1);
        return s;
    }

    @Test public void theNotificationShowsTheSongAndItsButtons() {
        PlaybackService svc = running(true, "Feeling Good").get();
        Notification n = shadowOf(svc).getLastForegroundNotification();
        assertNotNull("in Android's media playback place", n);
        assertEquals("Feeling Good", n.extras.getString(Notification.EXTRA_TITLE));
        assertEquals("Nina Simone", n.extras.getString(Notification.EXTRA_TEXT));
        assertEquals(3, n.actions.length);
        assertEquals("Back", n.actions[0].title.toString());
        assertEquals("Pause", n.actions[1].title.toString());
        assertEquals("Next", n.actions[2].title.toString());
        assertTrue("not swiped away while it plays", (n.flags & Notification.FLAG_ONGOING_EVENT) != 0);
        assertSame(svc, PlaybackService.instance);
    }

    @Test public void pausedTheButtonSaysPlay() {
        PlaybackService svc = running(true, "A").get();
        PlaybackService.update(app, "A", "B", "", "", false, 0, 9000);
        Notification n = shadowOf(app.getSystemService(android.app.NotificationManager.class)).getNotification(PlaybackService.NOTE_ID);
        assertEquals("Play", n.actions[1].title.toString());
        assertSame(svc, PlaybackService.instance);
    }

    @Test public void pausedTenMinutesItLetsGo() {
        PlaybackService svc = running(true, "A").get();
        PlaybackService.update(app, "A", "B", "", "", false, 0, 9000);
        ShadowService s = shadowOf(svc);
        shadowOf(Looper.getMainLooper()).idleFor(Duration.ofMinutes(9));
        assertFalse(s.isStoppedBySelf());
        shadowOf(Looper.getMainLooper()).idleFor(Duration.ofMinutes(2));
        assertTrue("Android's playback place let go", s.isStoppedBySelf());
        Notification left = shadowOf(app.getSystemService(android.app.NotificationManager.class)).getNotification(PlaybackService.NOTE_ID);
        assertNotNull("the paused song stays in the notifications", left);
        assertEquals("and can be swiped away", 0, left.flags & Notification.FLAG_ONGOING_EVENT);
    }

    @Test public void playingAgainItStays() {
        PlaybackService svc = running(true, "A").get();
        PlaybackService.update(app, "A", "B", "", "", false, 0, 9000);
        shadowOf(Looper.getMainLooper()).idleFor(Duration.ofMinutes(5));
        PlaybackService.update(app, "A", "B", "", "", true, 0, 9000);
        shadowOf(Looper.getMainLooper()).idleFor(Duration.ofMinutes(20));
        assertFalse(shadowOf(svc).isStoppedBySelf());
    }

    @Test public void clearedNothingIsLeft() {
        PlaybackService svc = running(true, "A").get();
        PlaybackService.clear(app);
        assertTrue(shadowOf(svc).isStoppedBySelf());
        assertTrue(shadowOf(svc).isForegroundStopped());
        assertTrue("the notification removed", shadowOf(svc).getNotificationShouldRemoved());
    }

    @Test public void theButtonsAreTheSessions() {
        PlaybackService.update(app, "A", "B", "", "", true, 0, 9000);
        assertTrue(PlaybackService.session.isActive());
    }

    @Test public void onlyHttpsCoversAreFetched() {
        PlaybackService.update(app, "A", "B", "", "http://plain.test/a.jpg", true, 0, 9000);
        assertNull(PlaybackService.metadata().getBitmap(MediaMetadataCompat.METADATA_KEY_ALBUM_ART));
    }

    // ---------------------------------------------------------------- a button with no page (the process had just begun)

    static Intent button(int keyCode) {
        return new Intent(Intent.ACTION_MEDIA_BUTTON).putExtra(Intent.EXTRA_KEY_EVENT, new android.view.KeyEvent(android.view.KeyEvent.ACTION_DOWN, keyCode));
    }

    ServiceController<PlaybackService> startedByAButton(int keyCode) {
        PageHost.forgetForTests();   // (no page: the process has just begun)
        PlaybackService.update(app, "", "", "", "", false, 0, 0);   // (nothing playing: the earlier tests' song isn't)
        if (PlaybackService.session != null) PlaybackService.session.release();
        PlaybackService.session = null;
        return Robolectric.buildService(PlaybackService.class, button(keyCode)).create().startCommand(0, 1);
    }

    @Test public void aButtonWithNoPageMakesThePageAndWaitsForItToListen() {
        startedByAButton(android.view.KeyEvent.KEYCODE_MEDIA_PLAY);
        PlaybackService.BUTTONS.onPlay();   // (Android hands the button to the session's callback; Robolectric has no media system to do it)
        idle();
        PageHost host = PageHost.peek();
        assertNotNull("the service made the page", host);
        assertNull("nobody to tell yet", shadowOf(host.page()).getLastEvaluatedJavascript());
        host.bridge.listen("SoranixNative", "media");   // (the page loaded and listens)
        idle();
        String js = shadowOf(host.page()).getLastEvaluatedJavascript();
        assertNotNull("the button reaches the page that came up for it", js);
        assertTrue(js, js.contains("\\\"action\\\":\\\"play\\\""));
    }

    @Test public void startedByAButtonTheServiceWaitsForThePageBeforeLettingGo() {
        ServiceController<PlaybackService> sc = startedByAButton(android.view.KeyEvent.KEYCODE_MEDIA_PLAY);
        ShadowService s = shadowOf(sc.get());
        idle();
        shadowOf(Looper.getMainLooper()).idleFor(Duration.ofSeconds(25));
        assertFalse("the page is still loading: not let go", s.isStoppedBySelf());
        assertNotNull("in Android's media place meanwhile", s.getLastForegroundNotification());
        shadowOf(Looper.getMainLooper()).idleFor(Duration.ofSeconds(10));
        assertTrue("nothing started to play: let go (no notification for nothing)", s.isStoppedBySelf());
    }

    @Test public void ifThePageStartsPlayingTheServiceStays() {
        ServiceController<PlaybackService> sc = startedByAButton(android.view.KeyEvent.KEYCODE_MEDIA_PLAY);
        ShadowService s = shadowOf(sc.get());
        idle();
        shadowOf(Looper.getMainLooper()).idleFor(Duration.ofSeconds(10));
        PlaybackService.update(app, "Feeling Good", "Nina Simone", "", "", true, 0, 177000);   // (the page: it plays)
        shadowOf(Looper.getMainLooper()).idleFor(Duration.ofMinutes(20));
        assertFalse(s.isStoppedBySelf());
    }

    @Test public void aFreshSessionAnswersTheButtonsFromTheStart() {
        PlaybackService.ensureSession(app);
        assertEquals("paused, with every button on offer", PlaybackStateCompat.STATE_PAUSED, PlaybackService.session.getController().getPlaybackState().getState());
        long actions = PlaybackService.session.getController().getPlaybackState().getActions();
        assertTrue((actions & PlaybackStateCompat.ACTION_PLAY) != 0);
        assertTrue((actions & PlaybackStateCompat.ACTION_PLAY_PAUSE) != 0);
        assertTrue((actions & PlaybackStateCompat.ACTION_SKIP_TO_NEXT) != 0);
    }
}
