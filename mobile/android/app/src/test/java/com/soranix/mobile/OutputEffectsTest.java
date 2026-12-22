package com.soranix.mobile;

import static org.junit.Assert.*;

import org.junit.Test;
import org.junit.runner.RunWith;
import org.robolectric.RobolectricTestRunner;
import org.robolectric.annotation.Config;

/** OutputEq and OutputMeter: Spotify Premium's equalizer and visualizers, on the phone's output. */
@RunWith(RobolectricTestRunner.class)
@Config(sdk = 34)
public class OutputEffectsTest {
    static final double[] FLAT = new double[10];
    static final double[] RAMP = { 1, 2, 3, 4, 5, 6, 7, 8, 9, 10 };   // (Winamp's 70 Hz .. 16 kHz sliders)

    // ---------------------------------------------------------------- the equalizer: Winamp's 10 sliders on the phone's bands

    @Test public void aBandOnAWinampSliderTakesThatSlider() {
        assertEquals(1, OutputEq.at(70, RAMP), 1e-9);
        assertEquals(5, OutputEq.at(1000, RAMP), 1e-9);
        assertEquals(10, OutputEq.at(16000, RAMP), 1e-9);
    }

    @Test public void aBandBetweenTwoSlidersIsBetweenThemOnALogScale() {
        // 600 Hz .. 1 kHz: halfway on a log scale is sqrt(600 * 1000) Hz
        assertEquals(4.5, OutputEq.at(Math.sqrt(600 * 1000), RAMP), 1e-9);
        double at800 = OutputEq.at(800, RAMP);
        assertTrue(at800 > 4 && at800 < 5);
    }

    @Test public void belowAndAboveTheSlidersTheEndOnes() {
        assertEquals(1, OutputEq.at(20, RAMP), 1e-9);
        assertEquals(10, OutputEq.at(20000, RAMP), 1e-9);
    }

    @Test public void flatIsFlat() {
        for (double hz : new double[]{ 30, 60, 230, 910, 3600, 14000 }) assertEquals(0, OutputEq.at(hz, FLAT), 1e-9);
    }

    // ---------------------------------------------------------------- the meter: the phone's spectrum as Web Audio's

    static byte[] fft(int bins, int re, int im) {
        byte[] f = new byte[bins * 2];
        for (int k = 0; k < bins; k++) { f[2 * k] = (byte) re; f[2 * k + 1] = (byte) im; }
        return f;
    }

    @Test public void aFrameIs1024BandsThen2048Samples() {
        byte[] out = OutputMeter.frame(fft(512, 0, 0), new byte[1024], 1024, new double[1024], -15);
        assertEquals(1024 + 2048, out.length);
    }

    @Test public void silenceIsTheBottomOfTheScale() {
        byte[] out = OutputMeter.frame(fft(512, 0, 0), new byte[1024], 1024, new double[1024], -15);
        for (int i = 0; i < 1024; i++) assertEquals(0, out[i] & 0xff);
    }

    @Test public void louderIsHigherAndKeptOnTheScale() {
        double[] s1 = new double[1024], s2 = new double[1024];
        for (int n = 0; n < 40; n++) { OutputMeter.frame(fft(512, 10, 0), new byte[1024], 1024, s1, -15); OutputMeter.frame(fft(512, 127, 0), new byte[1024], 1024, s2, -15); }
        byte[] quiet = OutputMeter.frame(fft(512, 10, 0), new byte[1024], 1024, s1, -15);
        byte[] loud = OutputMeter.frame(fft(512, 127, 0), new byte[1024], 1024, s2, -15);
        assertTrue((loud[100] & 0xff) > (quiet[100] & 0xff));
        assertTrue((loud[100] & 0xff) <= 255);
    }

    @Test public void smoothedOverFramesAsTheAnalyserIs() {
        double[] s = new double[1024];
        int first = OutputMeter.frame(fft(512, 127, 0), new byte[1024], 1024, s, -15)[100] & 0xff;
        int second = OutputMeter.frame(fft(512, 127, 0), new byte[1024], 1024, s, -15)[100] & 0xff;
        assertTrue("rises over frames, not at once", first > 0 && second > first);
    }

    @Test public void theGainMovesTheBars() {
        int lower = OutputMeter.frame(fft(512, 40, 0), new byte[1024], 1024, new double[1024], -15)[100] & 0xff;
        int higher = OutputMeter.frame(fft(512, 40, 0), new byte[1024], 1024, new double[1024], 0)[100] & 0xff;
        assertTrue(higher > lower);
    }

    @Test public void theWaveformStretchedTo2048Samples() {
        byte[] wave = new byte[1024];
        for (int i = 0; i < 1024; i++) wave[i] = (byte) i;
        byte[] out = OutputMeter.frame(fft(512, 0, 0), wave, 512, new double[1024], -15);
        assertEquals(wave[0], out[1024]);
        assertEquals("a 512-sample capture, each sample four times", wave[1], out[1024 + 4]);
        assertEquals(wave[511], out[1024 + 2047]);
    }

    // (Android's own Equalizer and Visualizer aren't run here: Robolectric's stand-ins for them
    //  are incomplete. They're checked on a device.)
}
