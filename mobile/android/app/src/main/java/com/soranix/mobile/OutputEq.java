package com.soranix.mobile;

import android.media.audiofx.Equalizer;

/**
 * The equalizer for sound Soranix's pages can't reach (Spotify Premium's protected sound):
 * Android's own Equalizer on the phone's output. Phones have a few bands (often 5) where Winamp
 * has 10: each phone band takes the Winamp sliders at its frequency (read between the two
 * nearest, on a log scale), plus the preamp. Off: the phone's sound as it was.
 */
final class OutputEq {
    private static final double[] WINAMP_HZ = { 70, 180, 320, 600, 1000, 3000, 6000, 12000, 14000, 16000 };
    private Equalizer eq;

    synchronized String set(boolean on, double pre, double[] bands) {
        if (!on) { off(); return "off"; }
        if (eq == null) { eq = new Equalizer(1000, 0); }
        short n = eq.getNumberOfBands();
        short[] range = eq.getBandLevelRange();   // millibels
        StringBuilder done = new StringBuilder();
        for (short b = 0; b < n; b++) {
            double hz = eq.getCenterFreq(b) / 1000.0;
            double db = at(hz, bands) + pre;
            short mb = (short) Math.max(range[0], Math.min(range[1], Math.round(db * 100)));
            eq.setBandLevel(b, mb);
            done.append(Math.round(hz)).append("Hz:").append(mb / 100.0).append("dB ");
        }
        eq.setEnabled(true);
        return done.toString().trim();
    }

    /** The Winamp sliders' level at hz (between the two nearest, on a log scale). */
    static double at(double hz, double[] g) {
        if (hz <= WINAMP_HZ[0]) return g[0];
        for (int i = 1; i < WINAMP_HZ.length; i++) {
            if (hz <= WINAMP_HZ[i]) {
                double t = Math.log(hz / WINAMP_HZ[i - 1]) / Math.log(WINAMP_HZ[i] / WINAMP_HZ[i - 1]);
                return g[i - 1] + t * (g[i] - g[i - 1]);
            }
        }
        return g[g.length - 1];
    }

    synchronized void off() {
        if (eq == null) return;
        try { eq.setEnabled(false); eq.release(); } catch (Exception ignored) { }
        eq = null;
    }
}
