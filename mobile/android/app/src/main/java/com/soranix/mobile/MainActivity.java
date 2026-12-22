package com.soranix.mobile;

import android.content.Intent;
import android.net.Uri;
import android.os.Bundle;
import android.webkit.ValueCallback;
import android.webkit.WebChromeClient;
import android.widget.FrameLayout;

import androidx.activity.OnBackPressedCallback;
import androidx.activity.result.ActivityResultLauncher;
import androidx.activity.result.contract.ActivityResultContracts;
import androidx.appcompat.app.AppCompatActivity;
import androidx.core.graphics.Insets;
import androidx.core.view.ViewCompat;
import androidx.core.view.WindowInsetsCompat;

import org.json.JSONObject;

/**
 * The screen: it shows the player page and does what needs a window. The page is not its own (see
 * PageHost): the screen borrows it while it is on view (onStart / onStop), so the app plays,
 * answers the media buttons and the car the same with the screen closed.
 *
 * What a window is for: the page's room inside the status and gesture bars, the Back button, going
 * to the background, Android's permission dialogs, and the file picker.
 */
public class MainActivity extends AppCompatActivity implements PageHost.Screen {
    private FrameLayout root;
    private PageHost host;
    private Runnable afterPermission;
    private ValueCallback<Uri[]> pendingFiles;
    private ActivityResultLauncher<String> permissionLauncher;
    private ActivityResultLauncher<Intent> fileLauncher;

    @Override
    public void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        // (the launch theme is the splash; the player's own after it)
        getApplication().setTheme(R.style.AppTheme_NoActionBar);
        setTheme(R.style.AppTheme_NoActionBar);

        root = new FrameLayout(this);
        setContentView(root);
        // The page (and a hidden page shown to sign in) inside the status bar, the gesture bar and
        // any cutout: the room those take is the window's own dark colour (Android 15 and later
        // draw every app edge to edge; before that these are nothing)
        ViewCompat.setOnApplyWindowInsetsListener(root, (v, windowInsets) -> {
            Insets in = windowInsets.getInsets(WindowInsetsCompat.Type.systemBars() | WindowInsetsCompat.Type.displayCutout());
            v.setPadding(in.left, in.top, in.right, in.bottom);
            return WindowInsetsCompat.CONSUMED;
        });

        permissionLauncher = registerForActivityResult(new ActivityResultContracts.RequestPermission(), granted -> {
            Runnable then = afterPermission; afterPermission = null;
            if (then != null) then.run();
        });
        fileLauncher = registerForActivityResult(new ActivityResultContracts.StartActivityForResult(), result -> {
            ValueCallback<Uri[]> cb = pendingFiles; pendingFiles = null;
            if (cb != null) cb.onReceiveValue(WebChromeClient.FileChooserParams.parseResult(result.getResultCode(), result.getData()));
        });

        // Back is the page's (it closes a window, then goes to the background); where the page isn't
        // listening yet, Android's own
        getOnBackPressedDispatcher().addCallback(this, new OnBackPressedCallback(true) {
            @Override public void handleOnBackPressed() {
                PageBridge b = host.bridge;
                if (b.listening("App", "backButton")) {
                    try { b.emit("App", "backButton", new JSONObject().put("canGoBack", false)); } catch (org.json.JSONException ignored) { }
                    return;
                }
                setEnabled(false);
                getOnBackPressedDispatcher().onBackPressed();
                setEnabled(true);
            }
        });

        host = PageHost.get(this);
    }

    @Override protected void onStart() {
        super.onStart();
        host.attach(this);
    }

    @Override protected void onStop() {
        host.detach(this);
        super.onStop();
    }

    // ---------------------------------------------------------------- what the page asks of a window

    @Override public FrameLayout root() { return root; }

    @Override public android.app.Activity activity() { return this; }

    @Override public void minimize() { moveTaskToBack(true); }

    @Override public void requestPermission(String permission, Runnable done) {
        afterPermission = done;
        permissionLauncher.launch(permission);
    }

    @Override public boolean chooseFile(ValueCallback<Uri[]> result, WebChromeClient.FileChooserParams params) {
        if (pendingFiles != null) pendingFiles.onReceiveValue(null);   // (one at a time)
        pendingFiles = result;
        try {
            fileLauncher.launch(params.createIntent());
            return true;
        } catch (Exception e) {
            pendingFiles = null;
            return false;
        }
    }
}
