package dev.radaiko.gourmetclient;

import android.app.NativeActivity;
import android.content.ComponentName;
import android.content.pm.ApplicationInfo;
import android.content.pm.ActivityInfo;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.os.Build;
import android.os.Bundle;
import android.util.Log;
import android.view.View;
import android.view.WindowInsets;

import dev.radaiko.snackpilot.PlatformBridge;

/**
 * NativeActivity host for the Rust gpui-kit app (task 2.1 spike).
 *
 * Follows the gpui-mobile example's GpuiActivity (rev 0b882efd) minus the
 * AndroidX splash screen: NativeActivity's dlopen does not register the
 * library with the app classloader, so we load it explicitly via
 * System.loadLibrary using the android.app.lib_name manifest meta-data.
 *
 * Task 3.4 adds the platform-bridge hooks: registers with {@link PlatformBridge}
 * for permission prompts and forwards permission results back into Rust. The
 * intent extra "snackpilot.debug"="exercise" runs the bridge exercise
 * (credential round trip, fire/schedule/cancel notifications) on debuggable
 * builds only — no UI path ever sets that extra, and exported release builds
 * ignore it.
 */
public class SnackPilotActivity extends NativeActivity {

    private static volatile boolean sNativeLibLoaded = false;

    /** Drives the Rust debug exercise (android.rs); static so the symbol stays
     *  Java_..._SnackPilotActivity_nativeDebugExercise. */
    private static native void nativeDebugExercise();

    /** Geofence transitions into the Rust model (android.rs); static so the
     *  symbol stays Java_..._SnackPilotActivity_nativeOnGeofenceEvent. */
    private static native void nativeOnGeofenceEvent(boolean inside);

    /** Pump handed to {@link dev.radaiko.snackpilot.GeofenceBroadcastReceiver};
     *  set once the native library is loaded, so it is null (event dropped) in
     *  a process spawned only for the broadcast, where the symbols do not
     *  exist yet. */
    public interface GeofencePump {
        void onTransition(boolean inside);
    }

    private static volatile GeofencePump sGeofencePump = null;

    /** The pump, or null while the native library is not loaded in this process. */
    public static GeofencePump getGeofencePump() {
        return sGeofencePump;
    }

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        PlatformBridge.INSTANCE.setActivity(this);
        // The cutout must stay inside the window, or the system letterboxes the
        // app below it and `getDisplayCutout()` reports null — the insets
        // listener then caches no hole at all (REQ-UI-15). The framework theme
        // this app uses predates cutouts and sets no mode, so state it here.
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            getWindow().getAttributes().layoutInDisplayCutoutMode =
                    android.view.WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES;
        }
        // Installed before NativeActivity's super.onCreate starts the native
        // app, so the first WindowInsets dispatch is cached before any frame.
        installInsetsListener();
        if (!sNativeLibLoaded) {
            try {
                // Query the real activity, not getComponentName(): launched from
                // the launcher it is the accent alias, which carries no meta-data.
                ActivityInfo ai = getPackageManager().getActivityInfo(
                        new ComponentName(this, SnackPilotActivity.class),
                        PackageManager.GET_META_DATA);
                String libName = ai.metaData.getString("android.app.lib_name");
                if (libName != null) {
                    System.loadLibrary(libName);
                    // Cache the Kotlin classes Rust calls into; must run here on
                    // the Java main thread right after the library is loaded.
                    PlatformBridge.INSTANCE.nativeCacheClass();
                    sNativeLibLoaded = true;
                }
            } catch (PackageManager.NameNotFoundException e) {
                // Querying our own activity — cannot happen.
            } catch (UnsatisfiedLinkError e) {
                // Already loaded by NativeActivity — fine.
                sNativeLibLoaded = true;
            }
        }
        if (sNativeLibLoaded) {
            sGeofencePump = inside -> nativeOnGeofenceEvent(inside);
        }
        super.onCreate(savedInstanceState);
        forwardScreen(getIntent());
        String debug = getIntent() == null ? null : getIntent().getStringExtra("snackpilot.debug");
        // The activity is exported, so gate the exercise on FLAG_DEBUGGABLE:
        // a release build must never run it (it writes real credentials),
        // whatever extras an external caller puts on the intent.
        if ("exercise".equals(debug)
                && (getApplicationInfo().flags & ApplicationInfo.FLAG_DEBUGGABLE) != 0) {
            // Runs the whole exercise through the Rust Platform bridge (android.rs).
            Log.i("SnackPilotBridge", "debug exercise requested");
            nativeDebugExercise();
        }
    }

    /**
     * The window's content rect can report no bottom inset when the system uses
     * gesture navigation (the bar is transparent), which left the tab bar over
     * the gesture indicator. Cache the live system-bar bottom inset and the
     * top-edge display cutout for the shell instead (SPI-2); a three-button
     * bar reports the same value here.
     */
    private void installInsetsListener() {
        View decor = getWindow().getDecorView();
        decor.setOnApplyWindowInsetsListener((view, insets) -> {
            int bottom;
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                bottom = insets.getInsets(WindowInsets.Type.systemBars()).bottom;
            } else {
                bottom = insets.getStableInsetBottom();
            }
            PlatformBridge.setBottomInsetPx(bottom);
            // Null when the window carries no hole; a zero-width view only
            // matters for a cutout that reports no rect, and the layout
            // listener re-dispatches once the decor has its real size.
            PlatformBridge.setCutoutBoxPx(cutoutBoxPx(insets, view.getWidth()));
            return insets;
        });
        // The first dispatch arrives before layout, with a zero-width view, so
        // the box is cached again once the decor has its real size.
        decor.addOnLayoutChangeListener((view, l, t, r, b, ol, ot, or, ob) -> {
            if (view.getWidth() != or - ol || view.getHeight() != ob - ot) {
                view.requestApplyInsets();
            }
        });
        decor.requestApplyInsets();
    }

    /**
     * The live display cutout in physical px as
     * `{safeLeft, safeTop, safeRight, holeLeft, holeRight, holeBottom}`, or
     * `null` when the window has no hole (REQ-UI-15).
     *
     * The shell reserves the top edge as a band, and the day strip — a
     * horizontal row that slides — also needs the hole's own left and right
     * edges: under a top-left punch hole a vertical band alone still lets the
     * first days slide beneath it. The top-edge hole is a bounding rect whose
     * `top` is 0; its bottom is the reserved depth. A bottom-edge cutout is
     * ignored: the app is portrait-locked and its gesture bar already reserves
     * the bottom.
     *
     * `windowWidthPx` is the view's own width, so a cutout that arrives with
     * no rect can still be described as the band that leaves `safeLeft` and
     * `safeRight` clear.
     */
    private static int[] cutoutBoxPx(WindowInsets insets, int windowWidthPx) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.P) {
            return null;
        }
        android.view.DisplayCutout cutout = insets.getDisplayCutout();
        if (cutout == null) {
            return null;
        }
        int safeLeft = cutout.getSafeInsetLeft();
        int safeRight = cutout.getSafeInsetRight();
        int safeTop = cutout.getSafeInsetTop();
        int holeLeft = 0;
        int holeRight = 0;
        int holeBottom = 0;
        for (android.graphics.Rect rect : cutout.getBoundingRects()) {
            if (rect.top <= 1) {
                holeLeft = holeLeft == 0 ? rect.left : Math.min(holeLeft, rect.left);
                holeRight = Math.max(holeRight, rect.right);
                holeBottom = Math.max(holeBottom, rect.bottom);
            }
        }
        // A top cutout with no rect reports its extent only through the safe
        // insets: everything outside them is the hole's band.
        if (holeLeft == 0 && holeRight == 0) {
            holeLeft = safeLeft;
            holeRight = Math.max(safeLeft, windowWidthPx - safeRight);
        }
        return new int[] { safeLeft, safeTop, safeRight, holeLeft, holeRight, holeBottom };
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        setIntent(intent);
        // A second notification tap while the app is open lands here.
        forwardScreen(intent);
    }

    /**
     * A tapped notification carries the screen it is about (v1 `data.screen`).
     * Rust maps the route to a tab; before the model exists the screen waits
     * there until `android_main` installs it.
     */
    private void forwardScreen(Intent intent) {
        if (!sNativeLibLoaded || intent == null) return;
        String screen = intent.getStringExtra("snackpilot.screen");
        if (screen != null && !screen.isEmpty()) {
            PlatformBridge.INSTANCE.openScreen(screen);
        }
    }

    @Override
    public void onRequestPermissionsResult(int requestCode, String[] permissions, int[] grantResults) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults);
        PlatformBridge.INSTANCE.onPermissionsResult(requestCode, grantResults);
    }

    @Override
    protected void onDestroy() {
        if (PlatformBridge.INSTANCE.getActivity() == this) {
            PlatformBridge.INSTANCE.setActivity(null);
        }
        super.onDestroy();
    }
}
