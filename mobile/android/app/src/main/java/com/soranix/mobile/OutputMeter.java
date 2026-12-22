package com.soranix.mobile;

import android.media.audiofx.Visualizer;
import android.util.Base64;

/**
 * The phone's own sound output, measured (Android's Visualizer on the output mix): for music
 * Soranix's pages can't hear themselves, Spotify Premium's protected sound. ~20 times a second
 * it gives the waveform (8-bit, centre 128, as Web Audio's) and the spectrum; both go to the
 * page in the shape the hidden YouTube Music page sends (1024 frequency bands, then 2048
 * waveform samples), so the same code feeds the visualizers. Needs the microphone permission
 * (Android's rule for this tool); nothing is recorded or kept.
 */
final class OutputMeter {
    interface Sink { void frame(String base64); }

    private Visualizer vis;
    private final byte[] wave = new byte[1024];
    private final double[] smooth = new double[1024];

    synchronized void start(Sink sink) {
        if (vis != null) return;
        vis = new Visualizer(0);
        vis.setEnabled(false);
        int[] range = Visualizer.getCaptureSizeRange();
        vis.setCaptureSize(Math.min(1024, range[1]));
        vis.setScalingMode(Visualizer.SCALING_MODE_NORMALIZED);   // (the same size at any volume)
        final int size = vis.getCaptureSize();
        vis.setDataCaptureListener(new Visualizer.OnDataCaptureListener() {
            @Override public void onWaveFormDataCapture(Visualizer v, byte[] w, int rate) {
                System.arraycopy(w, 0, wave, 0, Math.min(w.length, wave.length));
            }
            @Override public void onFftDataCapture(Visualizer v, byte[] fft, int rate) {
                sink.frame(Base64.encodeToString(frame(fft, wave, size, smooth, GAIN_DB), Base64.NO_WRAP));
            }
        }, Visualizer.getMaxCaptureRate(), true, true);
        vis.setEnabled(true);
    }

    /** One frame for the page, as Web Audio's analyser gives it: 1024 frequency bands (bytes,
     *  -100..-30 dB, smoothed 0.55 over the frames: smooth is kept between them), then 2048
     *  waveform samples (8-bit, centre 128), from the phone's spectrum (re, im pairs) and waveform. */
    static byte[] frame(byte[] fft, byte[] wave, int size, double[] smooth, double gainDb) {
        byte[] out = new byte[1024 + 2048];
        int bins = fft.length / 2;   // (re, im) pairs; [0] DC and [1] Nyquist are real only
        for (int i = 0; i < 1024; i++) {
            // Web Audio's 1024 bands over the same 0..Nyquist range as the phone's fewer ones
            int k = Math.max(1, Math.min(bins - 1, (int) ((long) i * bins / 1024)));
            double re = fft[2 * k], im = fft[2 * k + 1];
            double mag = Math.hypot(re, im) / 128.0;
            // dB as Web Audio's analyser maps it to a byte (-100..-30 dB): the phone's 8-bit
            // spectrum is about 70 dB higher, so it sits on the same scale
            double db = 20 * Math.log10(mag + 1e-7) - 30 + gainDb;
            double b = Math.max(0, Math.min(255, (db + 100) / 70 * 255));
            smooth[i] = 0.55 * smooth[i] + 0.45 * b;   // the analyser's smoothing (0.55)
            out[i] = (byte) Math.round(smooth[i]);
        }
        for (int i = 0; i < 2048; i++) out[1024 + i] = wave[(int) ((long) i * Math.min(size, wave.length) / 2048)];
        return out;
    }

    /** How much higher the phone's spectrum is drawn (to match Web Audio's look); set by the page. */
    // (-15 dB: measured on a Pixel 10 Pro XL with Spotify Premium, the phone's normalized spectrum
    //  sat ~15 dB above Web Audio's for the same kind of music, pegging the bars)
    static volatile double GAIN_DB = -15;

    synchronized void stop() {
        if (vis == null) return;
        try { vis.setEnabled(false); vis.release(); } catch (Exception ignored) { }
        vis = null;
    }
}
