package dungeonlearning.app;

import android.app.NativeActivity;
import android.content.ActivityNotFoundException;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Context;
import android.content.Intent;
import android.graphics.Insets;
import android.graphics.drawable.ColorDrawable;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Looper;
import android.util.Log;
import android.view.DisplayCutout;
import android.view.View;
import android.view.ViewGroup;
import android.view.Window;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.view.inputmethod.InputMethodManager;
import android.widget.Toast;
import android.window.OnBackInvokedCallback;
import android.window.OnBackInvokedDispatcher;

import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.concurrent.atomic.AtomicReference;

/**
 * Thin pure-Java NativeActivity host for Dungeon Learning ML & DL v3 (Rust + wgpu + egui).
 *
 * Zero AndroidX / Kotlin runtime dependencies: uses Android SDK framework APIs only.
 * Provides JNI bridge hooks for IME, safe-area insets, hardware/gesture Back,
 * Storage Access Framework (SAF) save import/export, clipboard, and offline Dungeon 3D WebView.
 */
public class MainActivity extends NativeActivity {

    private static final String TAG = "DungeonMainActivity";

    private static final int REQ_DUNGEON_3D = 3001;
    private static final int REQ_SAF_EXPORT = 3002;
    private static final int REQ_SAF_IMPORT = 3003;

    private static final int MAX_IO_BYTES = 1_048_576; // 1 MiB limit for SAF import & clipboard
    private static final long UI_SYNC_TIMEOUT_MS = 1_000L;
    private static final int COLOR_ABYSS = 0xFF0D0A1A;

    private final AtomicReference<String> pendingExportJson = new AtomicReference<>(null);
    private volatile int[] cachedSafeInsetsPx = new int[] {0, 0, 0, 0};
    private Object backInvokedCallback;

    // -------------------------------------------------------------------------
    // Native callbacks exported by crates/dungeon-app/src/android_bridge.rs
    // -------------------------------------------------------------------------

    private static native boolean nativeOnBackPressed();

    private static native void nativeOnSafImportResult(boolean ok, String payloadOrError);

    private static native void nativeOnSafExportResult(boolean ok, String message);

    private static native void nativeOnDungeon3DSelectFloor(int floorNumber);

    // -------------------------------------------------------------------------
    // Activity lifecycle
    // -------------------------------------------------------------------------

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        configureWindowChrome();
        installInsetsObserver();
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            backInvokedCallback = Api33BackHelper.register(this, this::handleBackNavigation);
        }
    }

    @Override
    protected void onDestroy() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU && backInvokedCallback != null) {
            Api33BackHelper.unregister(this, backInvokedCallback);
            backInvokedCallback = null;
        }
        pendingExportJson.set(null);
        super.onDestroy();
    }

    @Override
    @SuppressWarnings("deprecation")
    public void onBackPressed() {
        handleBackNavigation();
    }

    @Override
    protected void onActivityResult(int requestCode, int resultCode, Intent data) {
        super.onActivityResult(requestCode, resultCode, data);

        if (requestCode == REQ_DUNGEON_3D) {
            if (resultCode == RESULT_OK && data != null) {
                int floorNumber = data.getIntExtra(Dungeon3DActivity.EXTRA_SELECTED_FLOOR, 0);
                if (floorNumber > 0) {
                    safeNativeOnDungeon3DSelectFloor(floorNumber);
                }
            }
            return;
        }

        if (requestCode == REQ_SAF_EXPORT) {
            final String jsonPayload = pendingExportJson.getAndSet(null);
            if (resultCode != RESULT_OK || data == null || data.getData() == null) {
                safeNativeOnSafExportResult(false, "Ekspor dibatalkan.");
                return;
            }
            if (jsonPayload == null) {
                safeNativeOnSafExportResult(false, "Data save tidak tersedia untuk diekspor.");
                return;
            }
            final Uri targetUri = data.getData();
            writeSafExportAsync(targetUri, jsonPayload);
            return;
        }

        if (requestCode == REQ_SAF_IMPORT) {
            if (resultCode != RESULT_OK || data == null || data.getData() == null) {
                safeNativeOnSafImportResult(false, "Impor dibatalkan.");
                return;
            }
            final Uri sourceUri = data.getData();
            readSafImportAsync(sourceUri);
        }
    }

    // -------------------------------------------------------------------------
    // Public JNI entry points invoked by Rust (may be called off the UI thread)
    // -------------------------------------------------------------------------

    public void showSoftInput() {
        runOnUiThread(() -> {
            if (isFinishing() || isDestroyed()) {
                return;
            }
            View target = resolveInputTargetView();
            if (target == null) {
                return;
            }
            target.setFocusable(true);
            target.setFocusableInTouchMode(true);
            target.requestFocus();
            target.post(() -> {
                if (isFinishing() || isDestroyed()) {
                    return;
                }
                InputMethodManager imm =
                        (InputMethodManager) getSystemService(Context.INPUT_METHOD_SERVICE);
                boolean shown = false;
                if (imm != null) {
                    shown = imm.showSoftInput(target, InputMethodManager.SHOW_IMPLICIT);
                }
                if (!shown && Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                    Api30WindowHelper.showIme(target);
                }
            });
        });
    }

    public void hideSoftInput() {
        runOnUiThread(() -> {
            if (isFinishing() || isDestroyed()) {
                return;
            }
            View target = resolveInputTargetView();
            if (target == null) {
                return;
            }
            InputMethodManager imm =
                    (InputMethodManager) getSystemService(Context.INPUT_METHOD_SERVICE);
            if (imm != null && target.getWindowToken() != null) {
                imm.hideSoftInputFromWindow(target.getWindowToken(), 0);
            }
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                Api30WindowHelper.hideIme(target);
            }
        });
    }

    /**
     * Returns physical pixel safe-area insets as [top, bottom, left, right].
     */
    public int[] getSafeInsetsPx() {
        try {
            Window window = getWindow();
            if (window != null) {
                View decor = window.getDecorView();
                if (decor != null) {
                    WindowInsets insets = decor.getRootWindowInsets();
                    if (insets != null) {
                        int[] fresh = extractSafeInsets(insets);
                        cachedSafeInsetsPx = fresh;
                        return fresh.clone();
                    }
                }
            }
        } catch (Throwable t) {
            Log.w(TAG, "Fallback to cached safe insets: " + t.getMessage());
        }
        return cachedSafeInsetsPx.clone();
    }

    public void openDungeon3D(String stateJson) {
        final String payload = (stateJson != null && !stateJson.isEmpty()) ? stateJson : "{}";
        runOnUiThread(() -> {
            if (isFinishing() || isDestroyed()) {
                return;
            }
            try {
                Intent intent = new Intent(MainActivity.this, Dungeon3DActivity.class);
                intent.putExtra(Dungeon3DActivity.EXTRA_STATE_JSON, payload);
                startActivityForResult(intent, REQ_DUNGEON_3D);
            } catch (Throwable t) {
                Log.e(TAG, "Failed to launch Dungeon3DActivity", t);
                Toast.makeText(
                                MainActivity.this,
                                "Gagal membuka Dungeon 3D. Peta 2D tetap aktif.",
                                Toast.LENGTH_SHORT)
                        .show();
            }
        });
    }

    public void requestSafExport(String suggestedFileName, String jsonContent) {
        final String fileName =
                (suggestedFileName != null && !suggestedFileName.trim().isEmpty())
                        ? suggestedFileName.trim()
                        : "dungeon-learning-save.json";
        final String content = jsonContent != null ? jsonContent : "";
        pendingExportJson.set(content);

        runOnUiThread(() -> {
            if (isFinishing() || isDestroyed()) {
                pendingExportJson.set(null);
                safeNativeOnSafExportResult(false, "Aktivitas tidak aktif.");
                return;
            }
            try {
                Intent intent = new Intent(Intent.ACTION_CREATE_DOCUMENT);
                intent.addCategory(Intent.CATEGORY_OPENABLE);
                intent.setType("application/json");
                intent.putExtra(Intent.EXTRA_TITLE, fileName);
                startActivityForResult(intent, REQ_SAF_EXPORT);
            } catch (ActivityNotFoundException | SecurityException e) {
                pendingExportJson.set(null);
                Log.e(TAG, "SAF export picker unavailable", e);
                safeNativeOnSafExportResult(false, "Pemilih berkas tidak tersedia.");
            } catch (Throwable t) {
                pendingExportJson.set(null);
                Log.e(TAG, "SAF export launch error", t);
                safeNativeOnSafExportResult(false, "Gagal membuka dialog ekspor.");
            }
        });
    }

    public void requestSafImport() {
        runOnUiThread(() -> {
            if (isFinishing() || isDestroyed()) {
                safeNativeOnSafImportResult(false, "Aktivitas tidak aktif.");
                return;
            }
            try {
                Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT);
                intent.addCategory(Intent.CATEGORY_OPENABLE);
                // Allow */* so OEM file managers never grey out .json files with non-standard MIME types
                intent.setType("*/*");
                startActivityForResult(intent, REQ_SAF_IMPORT);
            } catch (ActivityNotFoundException | SecurityException e) {
                Log.e(TAG, "SAF import picker unavailable", e);
                safeNativeOnSafImportResult(false, "Pemilih berkas tidak tersedia.");
            } catch (Throwable t) {
                Log.e(TAG, "SAF import launch error", t);
                safeNativeOnSafImportResult(false, "Gagal membuka dialog impor.");
            }
        });
    }

    public boolean copyToClipboard(String text) {
        final String safeText = text != null ? text : "";
        if (Looper.myLooper() == Looper.getMainLooper()) {
            return copyToClipboardOnUiThread(safeText);
        }
        final AtomicBoolean result = new AtomicBoolean(false);
        final CountDownLatch latch = new CountDownLatch(1);
        runOnUiThread(() -> {
            try {
                result.set(copyToClipboardOnUiThread(safeText));
            } finally {
                latch.countDown();
            }
        });
        try {
            if (!latch.await(UI_SYNC_TIMEOUT_MS, TimeUnit.MILLISECONDS)) {
                Log.w(TAG, "Timed out waiting for copyToClipboard on UI thread");
                return false;
            }
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
            return false;
        }
        return result.get();
    }

    public String readFromClipboard() {
        if (Looper.myLooper() == Looper.getMainLooper()) {
            return readFromClipboardOnUiThread();
        }
        final AtomicReference<String> result = new AtomicReference<>(null);
        final CountDownLatch latch = new CountDownLatch(1);
        runOnUiThread(() -> {
            try {
                result.set(readFromClipboardOnUiThread());
            } finally {
                latch.countDown();
            }
        });
        try {
            if (!latch.await(UI_SYNC_TIMEOUT_MS, TimeUnit.MILLISECONDS)) {
                Log.w(TAG, "Timed out waiting for readFromClipboard on UI thread");
                return null;
            }
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
            return null;
        }
        return result.get();
    }

    // -------------------------------------------------------------------------
    // Internal helpers
    // -------------------------------------------------------------------------

    private void configureWindowChrome() {
        Window window = getWindow();
        if (window == null) {
            return;
        }
        window.setBackgroundDrawable(new ColorDrawable(COLOR_ABYSS));
        if (Build.VERSION.SDK_INT < 35) {
            @SuppressWarnings("deprecation")
            Runnable setBarColors = () -> {
                window.setStatusBarColor(COLOR_ABYSS);
                window.setNavigationBarColor(COLOR_ABYSS);
            };
            setBarColors.run();
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            View decor = window.getDecorView();
            if (decor != null) {
                decor.post(() -> Api30WindowHelper.useDarkSystemBars(decor));
            }
        }
    }

    private void installInsetsObserver() {
        Window window = getWindow();
        if (window == null) {
            return;
        }
        View decor = window.getDecorView();
        if (decor == null) {
            return;
        }
        decor.setOnApplyWindowInsetsListener((view, insets) -> {
            cachedSafeInsetsPx = extractSafeInsets(insets);
            return view.onApplyWindowInsets(insets);
        });
        decor.requestApplyInsets();
    }

    private View resolveInputTargetView() {
        View focus = getCurrentFocus();
        if (focus != null) {
            return focus;
        }
        Window window = getWindow();
        if (window == null) {
            return null;
        }
        View decor = window.getDecorView();
        if (decor == null) {
            return null;
        }
        View content = decor.findViewById(android.R.id.content);
        if (content instanceof ViewGroup) {
            ViewGroup group = (ViewGroup) content;
            if (group.getChildCount() > 0) {
                return group.getChildAt(0);
            }
        }
        return decor;
    }

    private void handleBackNavigation() {
        if (safeNativeOnBackPressed()) {
            return;
        }
        if (!moveTaskToBack(false)) {
            finish();
        }
    }

    private boolean copyToClipboardOnUiThread(String text) {
        if (isFinishing() || isDestroyed()) {
            return false;
        }
        try {
            ClipboardManager cm = (ClipboardManager) getSystemService(Context.CLIPBOARD_SERVICE);
            if (cm == null) {
                return false;
            }
            ClipData clip = ClipData.newPlainText("Dungeon Learning", text);
            cm.setPrimaryClip(clip);
            return true;
        } catch (Throwable t) {
            Log.e(TAG, "copyToClipboard failed", t);
            return false;
        }
    }

    private String readFromClipboardOnUiThread() {
        if (isFinishing() || isDestroyed()) {
            return null;
        }
        try {
            ClipboardManager cm = (ClipboardManager) getSystemService(Context.CLIPBOARD_SERVICE);
            if (cm == null || !cm.hasPrimaryClip()) {
                return null;
            }
            ClipData clip = cm.getPrimaryClip();
            if (clip == null || clip.getItemCount() == 0) {
                return null;
            }
            CharSequence raw = clip.getItemAt(0).coerceToText(this);
            if (raw == null) {
                return null;
            }
            // Fast char-length guard before UTF-8 byte encoding (every char >= 1 UTF-8 byte)
            if (raw.length() > MAX_IO_BYTES) {
                Log.w(TAG, "Clipboard content exceeds 1 MB cap");
                return null;
            }
            String text = raw.toString();
            if (text.getBytes(StandardCharsets.UTF_8).length > MAX_IO_BYTES) {
                Log.w(TAG, "Clipboard UTF-8 bytes exceed 1 MB cap");
                return null;
            }
            return text;
        } catch (Throwable t) {
            Log.e(TAG, "readFromClipboard failed", t);
            return null;
        }
    }

    private void writeSafExportAsync(Uri uri, String jsonPayload) {
        Thread worker = new Thread(() -> {
            byte[] bytes = jsonPayload.getBytes(StandardCharsets.UTF_8);
            try (OutputStream out = openTruncatingOutputStream(uri)) {
                if (out == null) {
                    safeNativeOnSafExportResult(false, "Gagal membuka tujuan berkas.");
                    return;
                }
                out.write(bytes);
                out.flush();
                safeNativeOnSafExportResult(true, "Save berhasil diekspor.");
            } catch (IOException | SecurityException e) {
                Log.e(TAG, "SAF export write failed", e);
                safeNativeOnSafExportResult(false, "Gagal menulis berkas: " + safeMessage(e));
            } catch (Throwable t) {
                Log.e(TAG, "Unexpected SAF export error", t);
                safeNativeOnSafExportResult(false, "Kesalahan saat mengekspor save.");
            }
        }, "dungeon-saf-export");
        worker.setDaemon(true);
        worker.start();
    }

    private OutputStream openTruncatingOutputStream(Uri uri) throws IOException {
        try {
            return getContentResolver().openOutputStream(uri, "wt");
        } catch (IllegalArgumentException | UnsupportedOperationException ignored) {
            // Some third-party SAF providers reject "wt" mode; fall back to default write mode
            return getContentResolver().openOutputStream(uri);
        }
    }

    private void readSafImportAsync(Uri uri) {
        Thread worker = new Thread(() -> {
            try (InputStream in = getContentResolver().openInputStream(uri)) {
                if (in == null) {
                    safeNativeOnSafImportResult(false, "Gagal membuka berkas yang dipilih.");
                    return;
                }
                ByteArrayOutputStream buffer = new ByteArrayOutputStream();
                byte[] chunk = new byte[8192];
                int totalBytes = 0;
                int read;
                while ((read = in.read(chunk)) != -1) {
                    totalBytes += read;
                    if (totalBytes > MAX_IO_BYTES) {
                        safeNativeOnSafImportResult(false, "Berkas terlalu besar (maks. 1 MB).");
                        return;
                    }
                    buffer.write(chunk, 0, read);
                }
                String content = new String(buffer.toByteArray(), StandardCharsets.UTF_8);
                if (!content.isEmpty() && content.charAt(0) == '\uFEFF') {
                    content = content.substring(1);
                }
                safeNativeOnSafImportResult(true, content);
            } catch (IOException | SecurityException e) {
                Log.e(TAG, "SAF import read failed", e);
                safeNativeOnSafImportResult(false, "Gagal membaca berkas: " + safeMessage(e));
            } catch (OutOfMemoryError oom) {
                Log.e(TAG, "SAF import OOM", oom);
                safeNativeOnSafImportResult(false, "Berkas terlalu besar untuk memori.");
            } catch (Throwable t) {
                Log.e(TAG, "Unexpected SAF import error", t);
                safeNativeOnSafImportResult(false, "Kesalahan saat membaca berkas save.");
            }
        }, "dungeon-saf-import");
        worker.setDaemon(true);
        worker.start();
    }

    private static int[] extractSafeInsets(WindowInsets insets) {
        if (insets == null) {
            return new int[] {0, 0, 0, 0};
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            return Api30WindowHelper.extractSafeInsets(insets);
        }
        @SuppressWarnings("deprecation")
        int top = insets.getSystemWindowInsetTop();
        @SuppressWarnings("deprecation")
        int bottom = insets.getSystemWindowInsetBottom();
        @SuppressWarnings("deprecation")
        int left = insets.getSystemWindowInsetLeft();
        @SuppressWarnings("deprecation")
        int right = insets.getSystemWindowInsetRight();

        DisplayCutout cutout = insets.getDisplayCutout();
        if (cutout != null) {
            top = Math.max(top, cutout.getSafeInsetTop());
            bottom = Math.max(bottom, cutout.getSafeInsetBottom());
            left = Math.max(left, cutout.getSafeInsetLeft());
            right = Math.max(right, cutout.getSafeInsetRight());
        }
        return new int[] {
            Math.max(0, top),
            Math.max(0, bottom),
            Math.max(0, left),
            Math.max(0, right)
        };
    }

    private static boolean safeNativeOnBackPressed() {
        try {
            return nativeOnBackPressed();
        } catch (UnsatisfiedLinkError e) {
            Log.w(TAG, "nativeOnBackPressed not yet linked: " + e.getMessage());
            return false;
        }
    }

    private static void safeNativeOnSafImportResult(boolean ok, String payloadOrError) {
        try {
            nativeOnSafImportResult(ok, payloadOrError != null ? payloadOrError : "");
        } catch (UnsatisfiedLinkError e) {
            Log.w(TAG, "nativeOnSafImportResult not yet linked: " + e.getMessage());
        }
    }

    private static void safeNativeOnSafExportResult(boolean ok, String message) {
        try {
            nativeOnSafExportResult(ok, message != null ? message : "");
        } catch (UnsatisfiedLinkError e) {
            Log.w(TAG, "nativeOnSafExportResult not yet linked: " + e.getMessage());
        }
    }

    private static void safeNativeOnDungeon3DSelectFloor(int floorNumber) {
        try {
            nativeOnDungeon3DSelectFloor(floorNumber);
        } catch (UnsatisfiedLinkError e) {
            Log.w(TAG, "nativeOnDungeon3DSelectFloor not yet linked: " + e.getMessage());
        }
    }

    private static String safeMessage(Throwable t) {
        String msg = t.getMessage();
        return (msg != null && !msg.trim().isEmpty()) ? msg.trim() : t.getClass().getSimpleName();
    }

    // -------------------------------------------------------------------------
    // Isolated API-level helpers (avoid ART VerifyError on Android 10 / API 29)
    // -------------------------------------------------------------------------

    private static final class Api30WindowHelper {
        static int[] extractSafeInsets(WindowInsets insets) {
            Insets safe = insets.getInsets(
                    WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout());
            return new int[] {
                Math.max(0, safe.top),
                Math.max(0, safe.bottom),
                Math.max(0, safe.left),
                Math.max(0, safe.right)
            };
        }

        static void showIme(View view) {
            WindowInsetsController controller = view.getWindowInsetsController();
            if (controller != null) {
                controller.show(WindowInsets.Type.ime());
            }
        }

        static void hideIme(View view) {
            WindowInsetsController controller = view.getWindowInsetsController();
            if (controller != null) {
                controller.hide(WindowInsets.Type.ime());
            }
        }

        static void useDarkSystemBars(View decor) {
            WindowInsetsController controller = decor.getWindowInsetsController();
            if (controller != null) {
                int lightMask = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS
                        | WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS;
                controller.setSystemBarsAppearance(0, lightMask);
            }
        }
    }

    private static final class Api33BackHelper {
        static Object register(MainActivity activity, Runnable onBack) {
            OnBackInvokedCallback callback = onBack::run;
            activity.getOnBackInvokedDispatcher().registerOnBackInvokedCallback(
                    OnBackInvokedDispatcher.PRIORITY_DEFAULT, callback);
            return callback;
        }

        static void unregister(MainActivity activity, Object callbackObj) {
            if (callbackObj instanceof OnBackInvokedCallback) {
                activity.getOnBackInvokedDispatcher()
                        .unregisterOnBackInvokedCallback((OnBackInvokedCallback) callbackObj);
            }
        }
    }
}
