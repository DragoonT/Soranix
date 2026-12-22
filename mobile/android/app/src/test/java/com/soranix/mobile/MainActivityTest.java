package com.soranix.mobile;

import static org.junit.Assert.*;
import static org.robolectric.Shadows.shadowOf;

import android.os.Looper;
import android.view.WindowInsets;
import android.webkit.WebView;
import android.widget.FrameLayout;

import org.junit.After;
import org.junit.Before;
import org.junit.Test;
import org.junit.runner.RunWith;
import org.robolectric.Robolectric;
import org.robolectric.RobolectricTestRunner;
import org.robolectric.android.controller.ActivityController;
import org.robolectric.annotation.Config;

/** MainActivity: the screen that shows the page the app owns, and does what needs a window. */
@RunWith(RobolectricTestRunner.class)
@Config(sdk = 34)
public class MainActivityTest {
    ActivityController<MainActivity> controller;
    MainActivity activity;

    @Before public void setUp() {
        PageHost.forgetForTests();
        controller = Robolectric.buildActivity(MainActivity.class).create();
        activity = controller.get();
    }
    @After public void tearDown() { PageHost.forgetForTests(); }

    void idle() { shadowOf(Looper.getMainLooper()).idle(); }

    @Test public void theScreenShowsThePageWhileItIsOnViewAndLetsItGoWhenItStops() {
        PageHost host = PageHost.peek();
        assertNotNull("the screen made the host (the page is the app's)", host);
        WebView page = host.page();
        assertNull("not shown before it starts", page.getParent());
        controller.start();
        FrameLayout root = activity.root();
        assertSame(root, page.getParent());
        assertSame(activity, host.screen());
        controller.stop();
        assertNull(page.getParent());
        assertNull(host.screen());
        assertSame("the same page, still running", page, host.page());
        controller.start();
        assertSame("shown again", root, host.page().getParent());
    }

    @Test public void aPageThatAlreadyExistsIsTheOneShown() {
        controller.destroy();
        PageHost existing = PageHost.peek();
        WebView page = existing.page();
        MainActivity second = Robolectric.buildActivity(MainActivity.class).create().start().get();
        assertSame(existing, PageHost.peek());
        assertSame(page, existing.page());
        assertSame(second.root(), page.getParent());
    }

    @Test public void backGoesToThePageWhenItListens() {
        controller.start();
        PageHost host = PageHost.peek();
        host.bridge.listen("App", "backButton");
        activity.getOnBackPressedDispatcher().onBackPressed();
        idle();
        assertFalse("the page decides", activity.isFinishing());
        String js = shadowOf(host.page()).getLastEvaluatedJavascript();
        assertTrue(js, js.startsWith("__sxHost.emit(\"App\",\"backButton\""));
    }

    @Test public void backIsAndroidsOwnWhereThePageIsNotListeningYet() {
        controller.start();
        activity.getOnBackPressedDispatcher().onBackPressed();
        assertTrue(activity.isFinishing());
    }

    @Test public void minimizingMovesTheAppToTheBackground() {
        controller.start();
        activity.minimize();
        assertFalse("the app goes to the background, it doesn't finish", activity.isFinishing());   // (what moveTaskToBack does isn't visible under Robolectric)
    }

    @Test public void thePagesRoomIsInsideTheBars() {
        controller.start();
        WindowInsets insets = new WindowInsets.Builder()
                .setInsets(WindowInsets.Type.systemBars(), android.graphics.Insets.of(10, 20, 30, 40)).build();
        activity.root().dispatchApplyWindowInsets(insets);
        assertEquals(10, activity.root().getPaddingLeft());
        assertEquals(20, activity.root().getPaddingTop());
        assertEquals(30, activity.root().getPaddingRight());
        assertEquals(40, activity.root().getPaddingBottom());
    }

    @Test public void aFilePickerOpensOnTheScreen() {
        controller.start();
        final boolean[] gave = { false };
        boolean ok = activity.chooseFile(uris -> gave[0] = true, new android.webkit.WebChromeClient.FileChooserParams() {
            @Override public int getMode() { return MODE_OPEN; }
            @Override public String[] getAcceptTypes() { return new String[] { "text/plain" }; }
            @Override public boolean isCaptureEnabled() { return false; }
            @Override public CharSequence getTitle() { return null; }
            @Override public String getFilenameHint() { return null; }
            @Override public android.content.Intent createIntent() { return new android.content.Intent(android.content.Intent.ACTION_GET_CONTENT).setType("text/plain"); }
        });
        assertTrue(ok);
        assertNotNull("the picker was started", shadowOf(activity).getNextStartedActivityForResult());
    }
}
