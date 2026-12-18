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
import android.text.InputType;
import android.util.Log;
import android.view.DisplayCutout;
import android.view.KeyCharacterMap;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewGroup;
import android.view.Window;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.view.inputmethod.BaseInputConnection;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;
import android.view.inputmethod.InputMethodManager;
import android.widget.FrameLayout;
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
 * Provides JNI bridge hooks for IME (via a real InputConnection proxy view), safe-area + IME
 * insets pushed from the UI thread, hardware/gesture Predictive Back, Storage Access Framework
 * (SAF) save import/export, clipboard, and offline Dungeon 3D WebView.
 */
public class MainActivity extends NativeActivity {

    private static final String TAG = "DungeonMainActivity";

    private static final int REQ_DUNGEON_3D = 3001;
    private static final int REQ_SAF_EXPORT = 3002;
    private static final int REQ_SAF_IMPORT = 3003;

    private static final int IME_KEY_BACKSPACE = 1;
    private static final int IME_KEY_ENTER = 2;
    private static final int MAX_IME_DELETE_SURROUNDING = 16;
    private static final int MAX_IME_COMPOSING_DELETE = 128;

    private static final int MAX_IO_BYTES = 1_048_576; // 1 MiB limit for SAF import & clipboard
    private static final long UI_SYNC_TIMEOUT_MS = 1_000L;
    private static final int COLOR_ABYSS = 0xFF0D0A1A;

    private final AtomicReference<String> pendingExportJson = new AtomicReference<>(null);
    private volatile int[] cachedSafeInsetsPx = new int[] {0, 0, 0, 0};
    private Object backInvokedCallback;
    private ImeProxyView imeProxyView;
    private boolean imeWanted = false;

    // -------------------------------------------------------------------------
    // Native callbacks exported by crates/dungeon-app/src/android_bridge.rs
    // -------------------------------------------------------------------------

    private static native boolean nativeOnBackPressed();

    private static native void nativeOnSafImportResult(boolean ok, String payloadOrError);

    private static native void nativeOnSafExportResult(boolean ok, String message);

    private static native void nativeOnDungeon3DSelectFloor(int floorNumber);

    private static native void nativeOnImeText(String text);

    private static native void nativeOnImeKey(int keyCode);

    private static native void nativeOnSafeInsetsChanged(int top, int bottom, int left, int right);

    // -------------------------------------------------------------------------
    // Activity lifecycle
    // -------------------------------------------------------------------------

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        configureWindowChrome();
        ensureImeProxyView();
        installInsetsObserver();
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            backInvokedCallback = Api33BackHelper.register(this, this::handleBackNavigation);
        }
    }

    @Override
    public void onAttachedToWindow() {
        super.onAttachedToWindow();
        ensureImeProxyView();
        Window window = getWindow();
        if (window != null) {
            View decor = window.getDecorView();
            if (decor != null) {
                updateAndPushSafeInsets(decor.getRootWindowInsets());
                decor.requestApplyInsets();
            }
        }
    }

    @Override
    public void onWindowFocusChanged(boolean hasFocus) {
        super.onWindowFocusChanged(hasFocus);
        if (hasFocus) {
            Window window = getWindow();
            if (window != null) {
                View decor = window.getDecorView();
                if (decor != null) {
                    updateAndPushSafeInsets(decor.getRootWindowInsets());
                    decor.requestApplyInsets();
                }
            }
        }
    }

    @Override
    public boolean dispatchTouchEvent(MotionEvent ev) {
        if (ev != null && ev.getActionMasked() == MotionEvent.ACTION_DOWN && imeProxyView != null) {
            imeProxyView.resetComposingState();
        }
        return super.dispatchTouchEvent(ev);
    }

    @Override
    protected void onDestroy() {
        imeWanted = false;
        if (imeProxyView != null) {
            imeProxyView.resetComposingState();
            imeProxyView = null;
        }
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
            imeWanted = true;
            ImeProxyView proxy = ensureImeProxyView();
            if (proxy == null) {
                return;
            }
            proxy.resetComposingState();
            proxy.setFocusable(true);
            proxy.setFocusableInTouchMode(true);
            proxy.requestFocus();
            proxy.post(() -> {
                if (!imeWanted || isFinishing() || isDestroyed()) {
                    return;
                }
                if (!proxy.hasFocus()) {
                    proxy.requestFocus();
                }
                InputMethodManager imm =
                        (InputMethodManager) getSystemService(Context.INPUT_METHOD_SERVICE);
                boolean shown = false;
                if (imm != null) {
                    shown = imm.showSoftInput(proxy, InputMethodManager.SHOW_IMPLICIT);
                }
                if (!shown && Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                    Api30WindowHelper.showIme(proxy);
                }
            });
        });
    }

    public void hideSoftInput() {
        runOnUiThread(() -> {
            imeWanted = false;
            if (isFinishing() || isDestroyed()) {
                return;
            }
            ImeProxyView proxy = imeProxyView;
            View tokenView = proxy;
            if (tokenView == null) {
                Window window = getWindow();
                tokenView = window != null ? window.getDecorView() : null;
            }
            if (proxy != null) {
                proxy.resetComposingState();
            }
            InputMethodManager imm =
                    (InputMethodManager) getSystemService(Context.INPUT_METHOD_SERVICE);
            if (imm != null && tokenView != null && tokenView.getWindowToken() != null) {
                imm.hideSoftInputFromWindow(tokenView.getWindowToken(), 0);
            }
            if (tokenView != null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                Api30WindowHelper.hideIme(tokenView);
            }
            if (proxy != null) {
                proxy.clearFocus();
            }
        });
    }

    /**
     * Returns physical pixel safe-area insets as [top, bottom, left, right].
     *
     * Safe to invoke from any thread: returns a defensive clone of the volatile cache
     * maintained strictly on the UI thread (zero off-UI-thread DecorView access).
     */
    public int[] getSafeInsetsPx() {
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

    private ImeProxyView ensureImeProxyView() {
        if (imeProxyView == null) {
            imeProxyView = new ImeProxyView(this);
        }
        if (imeProxyView.getParent() == null) {
            Window window = getWindow();
            ViewGroup host = null;
            if (window != null) {
                View decor = window.getDecorView();
                if (decor != null) {
                    View content = decor.findViewById(android.R.id.content);
                    if (content instanceof ViewGroup) {
                        host = (ViewGroup) content;
                    } else if (decor instanceof ViewGroup) {
                        host = (ViewGroup) decor;
                    }
                }
            }
            if (host != null) {
                ViewGroup.LayoutParams params =
                        (host instanceof FrameLayout)
                                ? new FrameLayout.LayoutParams(1, 1)
                                : new ViewGroup.LayoutParams(1, 1);
                host.addView(imeProxyView, params);
            }
        }
        return imeProxyView;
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
            updateAndPushSafeInsets(insets);
            return view.onApplyWindowInsets(insets);
        });
        decor.requestApplyInsets();
    }

    private void updateAndPushSafeInsets(WindowInsets insets) {
        if (insets == null) {
            return;
        }
        int[] fresh = extractSafeInsets(insets);
        cachedSafeInsetsPx = fresh;
        safeNativeOnSafeInsetsChanged(fresh[0], fresh[1], fresh[2], fresh[3]);
    }

    private void handleBackNavigation() {
        if (safeNativeOnBackPressed()) {
            return;
        }
        // Move task to background without calling finish() so returning to the app
        // resumes instantaneously without cold wgpu device/atlas re-initialization.
        moveTaskToBack(true);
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

    private static void safeNativeOnImeText(String text) {
        if (text == null || text.isEmpty()) {
            return;
        }
        try {
            nativeOnImeText(text);
        } catch (UnsatisfiedLinkError e) {
            Log.w(TAG, "nativeOnImeText not yet linked: " + e.getMessage());
        }
    }

    private static void safeNativeOnImeKey(int keyCode) {
        try {
            nativeOnImeKey(keyCode);
        } catch (UnsatisfiedLinkError e) {
            Log.w(TAG, "nativeOnImeKey not yet linked: " + e.getMessage());
        }
    }

    private static void safeNativeOnSafeInsetsChanged(int top, int bottom, int left, int right) {
        try {
            nativeOnSafeInsetsChanged(top, bottom, left, right);
        } catch (UnsatisfiedLinkError e) {
            Log.w(TAG, "nativeOnSafeInsetsChanged not yet linked: " + e.getMessage());
        }
    }

    private static String safeMessage(Throwable t) {
        String msg = t.getMessage();
        return (msg != null && !msg.trim().isEmpty()) ? msg.trim() : t.getClass().getSimpleName();
    }

    // -------------------------------------------------------------------------
    // Real Android IME proxy view & BaseInputConnection
    // -------------------------------------------------------------------------

    private static final class ImeProxyView extends View {
        private ImeInputConnection activeConnection;

        ImeProxyView(Context context) {
            super(context);
            setFocusable(true);
            setFocusableInTouchMode(true);
            setClickable(false);
            setLongClickable(false);
            setWillNotDraw(true);
        }

        void resetComposingState() {
            if (activeConnection != null) {
                activeConnection.resetComposingText();
            }
        }

        @Override
        public boolean onCheckIsTextEditor() {
            return true;
        }

        @Override
        public boolean onTouchEvent(MotionEvent event) {
            // Transparent 1x1 IME proxy must never consume touches intended for the game surface.
            return false;
        }

        @Override
        public InputConnection onCreateInputConnection(EditorInfo outAttrs) {
            if (outAttrs != null) {
                outAttrs.inputType =
                        InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS;
                outAttrs.imeOptions =
                        EditorInfo.IME_FLAG_NO_EXTRACT_UI | EditorInfo.IME_ACTION_DONE;
                outAttrs.initialSelStart = -1;
                outAttrs.initialSelEnd = -1;
            }
            ImeInputConnection connection = new ImeInputConnection(this);
            activeConnection = connection;
            return connection;
        }
    }

    private static final class ImeInputConnection extends BaseInputConnection {
        private String composingText = "";

        ImeInputConnection(View targetView) {
            super(targetView, false);
        }

        void resetComposingText() {
            composingText = "";
        }

        @Override
        public boolean commitText(CharSequence text, int newCursorPosition) {
            String next = text != null ? text.toString() : "";
            if (!composingText.isEmpty()) {
                emitDiffAndUpdate(composingText, next);
                composingText = "";
                return true;
            }
            if (!next.isEmpty()) {
                emitCommittedString(next);
            }
            return true;
        }

        @Override
        public boolean setComposingText(CharSequence text, int newCursorPosition) {
            String next = text != null ? text.toString() : "";
            emitDiffAndUpdate(composingText, next);
            composingText = next;
            return true;
        }

        @Override
        public boolean finishComposingText() {
            composingText = "";
            return true;
        }

        @Override
        public boolean deleteSurroundingText(int beforeLength, int afterLength) {
            composingText = "";
            if (beforeLength <= 0) {
                return false;
            }
            int count = Math.max(1, Math.min(beforeLength, MAX_IME_DELETE_SURROUNDING));
            for (int i = 0; i < count; i++) {
                safeNativeOnImeKey(IME_KEY_BACKSPACE);
            }
            return true;
        }

        @Override
        public boolean deleteSurroundingTextInCodePoints(int beforeLength, int afterLength) {
            return deleteSurroundingText(beforeLength, afterLength);
        }

        @Override
        public boolean sendKeyEvent(KeyEvent event) {
            if (event == null) {
                return false;
            }
            int keyCode = event.getKeyCode();
            int action = event.getAction();
            if (action == KeyEvent.ACTION_DOWN) {
                if (keyCode == KeyEvent.KEYCODE_DEL) {
                    composingText = "";
                    safeNativeOnImeKey(IME_KEY_BACKSPACE);
                    return true;
                }
                if (keyCode == KeyEvent.KEYCODE_ENTER
                        || keyCode == KeyEvent.KEYCODE_NUMPAD_ENTER) {
                    composingText = "";
                    safeNativeOnImeKey(IME_KEY_ENTER);
                    return true;
                }
                int ch = event.getUnicodeChar();
                if (ch != 0
                        && (ch & KeyCharacterMap.COMBINING_ACCENT) == 0
                        && !Character.isISOControl(ch)
                        && Character.isValidCodePoint(ch)) {
                    composingText = "";
                    safeNativeOnImeText(new String(Character.toChars(ch)));
                    return true;
                }
            } else if (action == KeyEvent.ACTION_UP) {
                if (keyCode == KeyEvent.KEYCODE_DEL
                        || keyCode == KeyEvent.KEYCODE_ENTER
                        || keyCode == KeyEvent.KEYCODE_NUMPAD_ENTER) {
                    return true;
                }
                int ch = event.getUnicodeChar();
                if (ch != 0
                        && (ch & KeyCharacterMap.COMBINING_ACCENT) == 0
                        && !Character.isISOControl(ch)
                        && Character.isValidCodePoint(ch)) {
                    return true;
                }
            }
            return super.sendKeyEvent(event);
        }

        @Override
        public boolean performEditorAction(int actionCode) {
            composingText = "";
            safeNativeOnImeKey(IME_KEY_ENTER);
            return true;
        }

        @Override
        public void closeConnection() {
            composingText = "";
            super.closeConnection();
        }

        private static void emitDiffAndUpdate(String previous, String next) {
            int prevIdx = 0;
            int nextIdx = 0;
            while (prevIdx < previous.length() && nextIdx < next.length()) {
                int prevCp = previous.codePointAt(prevIdx);
                int nextCp = next.codePointAt(nextIdx);
                if (prevCp != nextCp) {
                    break;
                }
                prevIdx += Character.charCount(prevCp);
                nextIdx += Character.charCount(nextCp);
            }
            int deleteCount = previous.codePointCount(prevIdx, previous.length());
            int clampedDeletes = Math.min(deleteCount, MAX_IME_COMPOSING_DELETE);
            for (int i = 0; i < clampedDeletes; i++) {
                safeNativeOnImeKey(IME_KEY_BACKSPACE);
            }
            if (nextIdx < next.length()) {
                emitCommittedString(next.substring(nextIdx));
            }
        }

        private static void emitCommittedString(String text) {
            if (text.indexOf('\n') < 0 && text.indexOf('\r') < 0) {
                if (!text.isEmpty()) {
                    safeNativeOnImeText(text);
                }
                return;
            }
            StringBuilder chunk = new StringBuilder();
            for (int i = 0; i < text.length(); i++) {
                char c = text.charAt(i);
                if (c == '\r') {
                    continue;
                }
                if (c == '\n') {
                    if (chunk.length() > 0) {
                        safeNativeOnImeText(chunk.toString());
                        chunk.setLength(0);
                    }
                    safeNativeOnImeKey(IME_KEY_ENTER);
                } else {
                    chunk.append(c);
                }
            }
            if (chunk.length() > 0) {
                safeNativeOnImeText(chunk.toString());
            }
        }
    }

    // -------------------------------------------------------------------------
    // Isolated API-level helpers (avoid ART VerifyError on Android 10 / API 29)
    // -------------------------------------------------------------------------

    private static final class Api30WindowHelper {
        static int[] extractSafeInsets(WindowInsets insets) {
            Insets sysAndCutout = insets.getInsets(
                    WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout());
            Insets ime = insets.getInsets(WindowInsets.Type.ime());
            return new int[] {
                Math.max(0, sysAndCutout.top),
                Math.max(0, Math.max(sysAndCutout.bottom, ime.bottom)),
                Math.max(0, sysAndCutout.left),
                Math.max(0, sysAndCutout.right)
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
