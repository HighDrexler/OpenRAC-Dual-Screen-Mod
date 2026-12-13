package dev.openrac.mods.dualscreen;

import android.app.Activity;
import android.app.Application;
import android.app.Presentation;
import android.content.Context;
import android.hardware.display.DisplayManager;
import android.media.AudioManager;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.util.Log;
import android.view.Display;
import android.view.WindowManager;

/**
 * Puts ReRAC's companion (WeaponWheel) on the second screen, as ReRAC's GameActivity.updateDisplays
 * does. The mod's native library loads this class from memory into OpenRAC's process and calls
 * {@link #start}; OpenRAC's own activity is not changed. The activity's lifecycle is followed through
 * Application.ActivityLifecycleCallbacks instead of the activity's own overrides.
 */
public final class Companion implements DisplayManager.DisplayListener, Application.ActivityLifecycleCallbacks {
    static final String TAG = "openrac-dual-screen";

    private static Companion instance;

    private final Activity activity;
    private final DisplayManager displays;
    private final Handler handler = new Handler(Looper.getMainLooper());
    private Presentation wheel;
    private int wheelDisplay = -1;
    private boolean resumed = true;

    /** Called by the native side on any thread. */
    public static void start(final Activity activity, final String game) {
        activity.runOnUiThread(new Runnable() {
            @Override public void run() {
                if (instance == null) instance = new Companion(activity);
            }
        });
    }

    private Companion(Activity activity) {
        this.activity = activity;
        displays = (DisplayManager) activity.getSystemService(Context.DISPLAY_SERVICE);
        displays.registerDisplayListener(this, handler);
        activity.getApplication().registerActivityLifecycleCallbacks(this);
        updateDisplays();
    }

    private void updateDisplays() {
        Display target = null;
        if (resumed) {
            int own = activity.getWindowManager().getDefaultDisplay().getDisplayId();
            for (Display display : displays.getDisplays()) {
                if (display.getDisplayId() != own
                    && display.getState() != Display.STATE_OFF && display.getState() != Display.STATE_UNKNOWN) {
                    target = display; break;
                }
            }
        }
        if (target != null && wheel != null && wheelDisplay == target.getDisplayId()) return;
        if (wheel != null) { wheel.dismiss(); wheel = null; wheelDisplay = -1; }
        if (target != null) {
            try {
                wheel = new Presentation(activity, target, android.R.style.Theme_Material_NoActionBar);
                wheel.setVolumeControlStream(AudioManager.STREAM_MUSIC);
                wheel.setContentView(new WeaponWheel(wheel.getContext()));
                wheel.getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
                wheel.getWindow().getDecorView().setSystemUiVisibility(5894);
                final Presentation created = wheel;
                wheel.setOnDismissListener(new android.content.DialogInterface.OnDismissListener() {
                    @Override public void onDismiss(android.content.DialogInterface d) {
                        if (wheel == created) { wheel = null; wheelDisplay = -1; Bridge.nativeSecondary(false); }
                    }
                });
                // Secondary touch must never become the controller/key focus window.
                wheel.getWindow().addFlags(WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE);
                wheel.show(); wheelDisplay = target.getDisplayId();
                Log.i(TAG, "companion on display " + wheelDisplay + " (" + target.getName() + ")");
            } catch (WindowManager.InvalidDisplayException e) { wheel = null; wheelDisplay = -1; }
        }
        Bridge.nativeSecondary(wheel != null);
    }

    @Override public void onDisplayAdded(int id) { updateDisplays(); }
    @Override public void onDisplayChanged(int id) { updateDisplays(); }
    @Override public void onDisplayRemoved(int id) { updateDisplays(); }

    @Override public void onActivityResumed(Activity a) { if (a == activity) { resumed = true; updateDisplays(); } }
    @Override public void onActivityPaused(Activity a) { if (a == activity) { resumed = false; updateDisplays(); } }
    @Override public void onActivityDestroyed(Activity a) {
        if (a != activity) return;
        resumed = false; updateDisplays();
        displays.unregisterDisplayListener(this);
        activity.getApplication().unregisterActivityLifecycleCallbacks(this);
        instance = null;
    }
    @Override public void onActivityCreated(Activity a, Bundle b) {}
    @Override public void onActivityStarted(Activity a) {}
    @Override public void onActivityStopped(Activity a) {}
    @Override public void onActivitySaveInstanceState(Activity a, Bundle b) {}
}
