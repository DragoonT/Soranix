package com.soranix.mobile;

/**
 * The player page, loaded again when it fails to load (MainActivity): after a short pause, then
 * longer ones, three times at most, so a page that can't load isn't reloaded forever (which kept
 * the app busy and the screen blank). A page that really loaded starts the count again. The web
 * view's own error page also "finishes" loading: that isn't a load.
 */
final class PageRetry {
    private static final long[] PAUSES = {300, 1000, 3000};
    private int tries;
    private boolean failed;

    /** How long to wait before loading it again (ms), or -1: no more tries. */
    synchronized long next() { return tries < PAUSES.length ? PAUSES[tries++] : -1; }
    /** It loaded: the next failure starts from the first try again. */
    synchronized void loaded() { tries = 0; }

    // the web view's news, as it comes
    synchronized void started() { failed = false; }
    synchronized void failed() { failed = true; }
    synchronized void finished() { if (!failed) loaded(); }
}
