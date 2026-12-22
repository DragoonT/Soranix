package com.soranix.mobile;

import static org.junit.Assert.*;

import org.junit.Test;

/** PageRetry: the player page loaded again when it fails, with pauses, a few times at most. */
public class PageRetryTest {

    @Test public void triesAgainWithLongerPausesThenGivesUp() {
        PageRetry r = new PageRetry();
        assertEquals(300, r.next());
        assertEquals(1000, r.next());
        assertEquals(3000, r.next());
        assertEquals("then it stops: no reloading forever", -1, r.next());
        assertEquals(-1, r.next());
    }

    @Test public void aPageThatLoadedStartsTheCountAgain() {
        PageRetry r = new PageRetry();
        r.next(); r.next(); r.next();
        r.loaded();
        assertEquals(300, r.next());
    }

    @Test public void anErrorPageFinishingIsNotALoad() {
        PageRetry r = new PageRetry();
        r.started();
        r.failed();
        assertEquals(300, r.next());
        r.finished();   // (the web view's error page)
        assertEquals("still counting", 1000, r.next());
        r.started();
        r.finished();   // (a load with no error this time)
        assertEquals(300, r.next());
    }
}
