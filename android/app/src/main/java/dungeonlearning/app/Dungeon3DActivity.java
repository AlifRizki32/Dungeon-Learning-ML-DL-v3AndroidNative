package dungeonlearning.app;

import android.app.Activity;
import android.content.Intent;
import android.content.res.AssetManager;
import android.graphics.Insets;
import android.graphics.drawable.ColorDrawable;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.util.Log;
import android.view.DisplayCutout;
import android.view.View;
import android.view.ViewGroup;
import android.view.ViewParent;
import android.view.Window;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.webkit.JavascriptInterface;
import android.webkit.RenderProcessGoneDetail;
import android.webkit.WebChromeClient;
import android.webkit.WebResourceError;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.FrameLayout;
import android.widget.Toast;
import android.window.OnBackInvokedCallback;
import android.window.OnBackInvokedDispatcher;

import org.json.JSONException;
import org.json.JSONObject;

import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import java.util.HashMap;
import java.util.Locale;
import java.util.Map;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/**
 * Dedicated 100% offline WebView host for Dungeon 3D (Three.js v2 bundle).
 *
 * Strictly enforces offline-only execution:
 * - Serves ONLY local APK assets from assets/dungeon3d/ on virtual host https://dungeon3d.local/
 * - Blocks all external hosts and network loads (setBlockNetworkLoads(true) + 403 empty response)
 * - Injects window.__DUNGEON_3D_STATE__ synchronously into index.html before module execution
 * - Exposes @JavascriptInterface "AndroidBridge" (close(), selectFloor(int))
 * - Releases all WebView / WebGL memory on destroy and gracefully finishes on WebView error/crash
 */
public class Dungeon3DActivity extends Activity {

    public static final String EXTRA_STATE_JSON = "dungeonlearning.app.EXTRA_STATE_JSON";
    public static final String EXTRA_SELECTED_FLOOR = "dungeonlearning.app.EXTRA_SELECTED_FLOOR";

    private static final String TAG = "Dungeon3DActivity";
    private static final String VIRTUAL_HOST = "dungeon3d.local";
    private static final String VIRTUAL_ORIGIN = "https://" + VIRTUAL_HOST;
    private static final String ENTRY_URL = VIRTUAL_ORIGIN + "/index.html";
    private static final String ASSET_PREFIX = "dungeon3d/";
    private static final String JS_BRIDGE_NAME = "AndroidBridge";
    private static final int COLOR_ABYSS = 0xFF0D0A1A;
    private static final Pattern HEAD_OPEN_TAG =
            Pattern.compile("<head(\\s[^>]*)?>", Pattern.CASE_INSENSITIVE);

    private FrameLayout rootContainer;
    private WebView webView;
    private String normalizedStateJson = "{}";
    private String safeStateJsLiteral = "{}";
    private Object backInvokedCallback;

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        configureWindowChrome();

        String rawState = getIntent() != null ? getIntent().getStringExtra(EXTRA_STATE_JSON) : null;
        normalizedStateJson = normalizeStateJson(rawState);
        safeStateJsLiteral = escapeForInlineScript(normalizedStateJson);

        rootContainer = new FrameLayout(this);
        rootContainer.setBackgroundColor(COLOR_ABYSS);
        rootContainer.setLayoutParams(new ViewGroup.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT));
        setContentView(rootContainer);
        applySafeAreaPadding(rootContainer);

        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            backInvokedCallback = Api33BackHelper.register(this, this::finishGracefully);
        }

        if (!hasBundledIndexHtml()) {
            Log.e(TAG, "Missing bundled asset: " + ASSET_PREFIX + "index.html");
            failAndReturnTo2D("Aset Dungeon 3D tidak ditemukan. Kembali ke Peta 2D.");
            return;
        }

        try {
            webView = createConfiguredWebView();
            rootContainer.addView(
                    webView,
                    new FrameLayout.LayoutParams(
                            ViewGroup.LayoutParams.MATCH_PARENT,
                            ViewGroup.LayoutParams.MATCH_PARENT));
            webView.loadUrl(ENTRY_URL);
        } catch (Throwable t) {
            Log.e(TAG, "Failed to initialize Dungeon 3D WebView", t);
            destroyWebViewSafely();
            failAndReturnTo2D("Dungeon 3D tidak tersedia di perangkat ini. Kembali ke Peta 2D.");
        }
    }

    @Override
    public void onAttachedToWindow() {
        super.onAttachedToWindow();
        if (rootContainer != null) {
            WindowInsets rootInsets = rootContainer.getRootWindowInsets();
            if (rootInsets != null) {
                int[] safe = extractSafeInsets(rootInsets);
                rootContainer.setPadding(safe[2], safe[0], safe[3], safe[1]);
            }
            rootContainer.requestApplyInsets();
        }
    }

    @Override
    protected void onResume() {
        super.onResume();
        if (webView != null) {
            webView.onResume();
            webView.resumeTimers();
        }
    }

    @Override
    protected void onPause() {
        if (webView != null) {
            webView.onPause();
            webView.pauseTimers();
        }
        super.onPause();
    }

    @Override
    @SuppressWarnings("deprecation")
    public void onBackPressed() {
        finishGracefully();
    }

    @Override
    protected void onDestroy() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU && backInvokedCallback != null) {
            Api33BackHelper.unregister(this, backInvokedCallback);
            backInvokedCallback = null;
        }
        destroyWebViewSafely();
        super.onDestroy();
    }

    // -------------------------------------------------------------------------
    // WebView construction & strict offline asset interception
    // -------------------------------------------------------------------------

    private WebView createConfiguredWebView() {
        WebView view = new WebView(this);
        view.setBackgroundColor(COLOR_ABYSS);
        view.setOverScrollMode(View.OVER_SCROLL_NEVER);
        view.setHorizontalScrollBarEnabled(false);
        view.setVerticalScrollBarEnabled(false);

        WebSettings settings = view.getSettings();
        settings.setJavaScriptEnabled(true);
        settings.setDomStorageEnabled(true);
        settings.setAllowFileAccess(false);
        settings.setAllowContentAccess(false);
        settings.setBlockNetworkLoads(true);
        settings.setBuiltInZoomControls(false);
        settings.setDisplayZoomControls(false);
        settings.setSupportZoom(false);
        settings.setSupportMultipleWindows(false);
        settings.setMediaPlaybackRequiresUserGesture(true);
        settings.setCacheMode(WebSettings.LOAD_NO_CACHE);

        view.addJavascriptInterface(new AndroidBridge(), JS_BRIDGE_NAME);
        view.setWebChromeClient(new WebChromeClient());
        view.setWebViewClient(new OfflineDungeonWebViewClient());
        return view;
    }

    private final class OfflineDungeonWebViewClient extends WebViewClient {

        @Override
        public WebResourceResponse shouldInterceptRequest(
                WebView view, WebResourceRequest request) {
            if (request == null || request.getUrl() == null) {
                return blockedResponse();
            }
            Uri uri = request.getUrl();
            String scheme = uri.getScheme();
            if ("data".equalsIgnoreCase(scheme)
                    || "blob".equalsIgnoreCase(scheme)
                    || "about".equalsIgnoreCase(scheme)) {
                // Local in-memory schemes (e.g. data:, favicon or Three.js data textures); zero network
                return null;
            }
            String host = uri.getHost();
            if (!"https".equalsIgnoreCase(scheme) || !VIRTUAL_HOST.equalsIgnoreCase(host)) {
                Log.w(TAG, "Blocked external WebView request: " + uri);
                return blockedResponse();
            }

            String assetPath = sanitizeRelativeAssetPath(uri.getPath());
            if (assetPath == null) {
                return notFoundResponse();
            }

            if ("index.html".equals(assetPath)) {
                return serveInjectedIndexHtml();
            }

            return serveLocalAsset(assetPath);
        }

        @Override
        public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest request) {
            if (request == null || request.getUrl() == null) {
                return true;
            }
            Uri uri = request.getUrl();
            // Block any navigation outside the local virtual origin
            return !("https".equalsIgnoreCase(uri.getScheme())
                    && VIRTUAL_HOST.equalsIgnoreCase(uri.getHost()));
        }

        @Override
        public void onPageFinished(WebView view, String url) {
            super.onPageFinished(view, url);
            if (view == null || isFinishing() || isDestroyed()) {
                return;
            }
            // Fallback guard if index.html could not be rewritten before parse
            String guardScript =
                    "if (typeof window.__DUNGEON_3D_STATE__ === 'undefined') {"
                            + "window.__DUNGEON_3D_STATE__ = " + safeStateJsLiteral + ";"
                            + "}";
            view.evaluateJavascript(guardScript, null);
        }

        @Override
        public void onReceivedError(
                WebView view, WebResourceRequest request, WebResourceError error) {
            super.onReceivedError(view, request, error);
            if (request != null && request.isForMainFrame()) {
                CharSequence desc = error != null ? error.getDescription() : "unknown";
                Log.e(TAG, "Main frame load error in Dungeon 3D: " + desc);
                failAndReturnTo2D("Gagal memuat Dungeon 3D. Kembali ke Peta 2D.");
            }
        }

        @Override
        public boolean onRenderProcessGone(WebView view, RenderProcessGoneDetail detail) {
            boolean crashed = detail != null && detail.didCrash();
            Log.e(TAG, "Dungeon 3D WebView render process gone (didCrash=" + crashed + ")");
            destroyWebViewSafely();
            failAndReturnTo2D("Renderer Dungeon 3D berhenti. Kembali ke Peta 2D.");
            // Return true so Android does not kill the host Rust 2D application process
            return true;
        }
    }

    private WebResourceResponse serveInjectedIndexHtml() {
        try (InputStream in = getAssets().open(ASSET_PREFIX + "index.html")) {
            byte[] rawBytes = readAllBytes(in);
            String html = new String(rawBytes, StandardCharsets.UTF_8);
            String stateScript =
                    "<script>window.__DUNGEON_3D_STATE__=" + safeStateJsLiteral + ";</script>";

            Matcher matcher = HEAD_OPEN_TAG.matcher(html);
            String injected;
            if (matcher.find()) {
                int insertPos = matcher.end();
                injected = html.substring(0, insertPos) + "\n" + stateScript + html.substring(insertPos);
            } else {
                injected = stateScript + "\n" + html;
            }

            byte[] outBytes = injected.getBytes(StandardCharsets.UTF_8);
            return new WebResourceResponse(
                    "text/html",
                    "UTF-8",
                    200,
                    "OK",
                    defaultResponseHeaders(),
                    new ByteArrayInputStream(outBytes));
        } catch (IOException e) {
            Log.e(TAG, "Failed to read bundled index.html", e);
            return notFoundResponse();
        }
    }

    private WebResourceResponse serveLocalAsset(String relativePath) {
        try {
            AssetManager assets = getAssets();
            InputStream stream = assets.open(ASSET_PREFIX + relativePath);
            String mimeType = guessMimeType(relativePath);
            String encoding = isUtf8TextMime(mimeType) ? "UTF-8" : null;
            return new WebResourceResponse(
                    mimeType,
                    encoding,
                    200,
                    "OK",
                    defaultResponseHeaders(),
                    stream);
        } catch (IOException e) {
            return notFoundResponse();
        }
    }

    private static WebResourceResponse notFoundResponse() {
        return new WebResourceResponse(
                "text/plain",
                "UTF-8",
                404,
                "Not Found",
                defaultResponseHeaders(),
                new ByteArrayInputStream(new byte[0]));
    }

    private static WebResourceResponse blockedResponse() {
        return new WebResourceResponse(
                "text/plain",
                "UTF-8",
                403,
                "Blocked Offline",
                defaultResponseHeaders(),
                new ByteArrayInputStream(new byte[0]));
    }

    private static Map<String, String> defaultResponseHeaders() {
        Map<String, String> headers = new HashMap<>(4);
        headers.put("Cache-Control", "no-store");
        headers.put("X-Content-Type-Options", "nosniff");
        headers.put("Access-Control-Allow-Origin", VIRTUAL_ORIGIN);
        return headers;
    }

    // -------------------------------------------------------------------------
    // JS <-> Android Bridge ("AndroidBridge")
    // -------------------------------------------------------------------------

    private final class AndroidBridge {

        @JavascriptInterface
        public void close() {
            runOnUiThread(Dungeon3DActivity.this::finishGracefully);
        }

        @JavascriptInterface
        public void selectFloor(int floor) {
            runOnUiThread(() -> {
                if (isFinishing() || isDestroyed()) {
                    return;
                }
                Intent data = new Intent();
                data.putExtra(EXTRA_SELECTED_FLOOR, floor);
                setResult(RESULT_OK, data);
                finish();
            });
        }

        @JavascriptInterface
        public String getInitialState() {
            return normalizedStateJson;
        }

        @JavascriptInterface
        public void onReady() {
            Log.d(TAG, "Dungeon 3D bundle reported ready");
        }
    }

    // -------------------------------------------------------------------------
    // Helpers & cleanup
    // -------------------------------------------------------------------------

    private boolean hasBundledIndexHtml() {
        try (InputStream stream = getAssets().open(ASSET_PREFIX + "index.html")) {
            return stream != null;
        } catch (IOException e) {
            return false;
        }
    }

    private void finishGracefully() {
        if (!isFinishing() && !isDestroyed()) {
            setResult(RESULT_CANCELED);
            finish();
        }
    }

    private void failAndReturnTo2D(String toastMessage) {
        runOnUiThread(() -> {
            if (!isFinishing() && !isDestroyed()) {
                Toast.makeText(Dungeon3DActivity.this, toastMessage, Toast.LENGTH_SHORT).show();
                setResult(RESULT_CANCELED);
                finish();
            }
        });
    }

    private void destroyWebViewSafely() {
        WebView view = webView;
        webView = null;
        if (view == null) {
            return;
        }
        try {
            view.stopLoading();
            view.onPause();
            view.removeJavascriptInterface(JS_BRIDGE_NAME);
            view.setWebViewClient(new WebViewClient());
            view.setWebChromeClient(null);
            view.loadUrl("about:blank");
            view.clearHistory();
            view.clearCache(true);
            view.removeAllViews();
            ViewParent parent = view.getParent();
            if (parent instanceof ViewGroup) {
                ((ViewGroup) parent).removeView(view);
            }
            view.destroy();
        } catch (Throwable t) {
            Log.w(TAG, "Non-fatal error while tearing down WebView: " + t.getMessage());
        }
    }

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

    private void applySafeAreaPadding(View container) {
        container.setOnApplyWindowInsetsListener((view, insets) -> {
            int[] safe = extractSafeInsets(insets);
            view.setPadding(safe[2], safe[0], safe[3], safe[1]);
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                return Api30WindowHelper.consumedInsets();
            }
            return consumeLegacyInsets(insets);
        });
        container.addOnAttachStateChangeListener(new View.OnAttachStateChangeListener() {
            @Override
            public void onViewAttachedToWindow(View v) {
                v.requestApplyInsets();
            }

            @Override
            public void onViewDetachedFromWindow(View v) {
                // No-op
            }
        });
        if (container.isAttachedToWindow()) {
            container.requestApplyInsets();
        }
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

    @SuppressWarnings("deprecation")
    private static WindowInsets consumeLegacyInsets(WindowInsets insets) {
        return insets.consumeSystemWindowInsets();
    }

    private static String normalizeStateJson(String rawJson) {
        if (rawJson == null || rawJson.trim().isEmpty()) {
            return "{}";
        }
        try {
            return new JSONObject(rawJson).toString();
        } catch (JSONException e) {
            Log.w(TAG, "Invalid stateJson passed to Dungeon3DActivity; defaulting to {}");
            return "{}";
        }
    }

    private static String escapeForInlineScript(String validJson) {
        // Prevent </script>, HTML comment, or JS line-separator breakout inside inline <script>
        return validJson
                .replace("<", "\\u003c")
                .replace(">", "\\u003e")
                .replace("&", "\\u0026")
                .replace("\u2028", "\\u2028")
                .replace("\u2029", "\\u2029");
    }

    private static String sanitizeRelativeAssetPath(String rawPath) {
        if (rawPath == null || rawPath.isEmpty() || "/".equals(rawPath)) {
            return "index.html";
        }
        String path = rawPath.startsWith("/") ? rawPath.substring(1) : rawPath;
        if (path.isEmpty()) {
            return "index.html";
        }
        if (path.contains("..") || path.contains("\\") || path.indexOf('\0') >= 0) {
            return null;
        }
        return path;
    }

    private static String guessMimeType(String path) {
        String lower = path.toLowerCase(Locale.US);
        if (lower.endsWith(".html") || lower.endsWith(".htm")) {
            return "text/html";
        }
        if (lower.endsWith(".js") || lower.endsWith(".mjs")) {
            return "application/javascript";
        }
        if (lower.endsWith(".css")) {
            return "text/css";
        }
        if (lower.endsWith(".svg")) {
            return "image/svg+xml";
        }
        if (lower.endsWith(".json")) {
            return "application/json";
        }
        if (lower.endsWith(".png")) {
            return "image/png";
        }
        if (lower.endsWith(".jpg") || lower.endsWith(".jpeg")) {
            return "image/jpeg";
        }
        if (lower.endsWith(".webp")) {
            return "image/webp";
        }
        if (lower.endsWith(".ico")) {
            return "image/x-icon";
        }
        if (lower.endsWith(".woff")) {
            return "font/woff";
        }
        if (lower.endsWith(".woff2")) {
            return "font/woff2";
        }
        if (lower.endsWith(".ttf")) {
            return "font/ttf";
        }
        if (lower.endsWith(".wasm")) {
            return "application/wasm";
        }
        if (lower.endsWith(".txt")) {
            return "text/plain";
        }
        return "application/octet-stream";
    }

    private static boolean isUtf8TextMime(String mimeType) {
        return "text/html".equals(mimeType)
                || "application/javascript".equals(mimeType)
                || "text/css".equals(mimeType)
                || "image/svg+xml".equals(mimeType)
                || "application/json".equals(mimeType)
                || "text/plain".equals(mimeType);
    }

    private static byte[] readAllBytes(InputStream in) throws IOException {
        ByteArrayOutputStream out = new ByteArrayOutputStream();
        byte[] buf = new byte[8192];
        int n;
        while ((n = in.read(buf)) != -1) {
            out.write(buf, 0, n);
        }
        return out.toByteArray();
    }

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

        static WindowInsets consumedInsets() {
            return WindowInsets.CONSUMED;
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
        static Object register(Dungeon3DActivity activity, Runnable onBack) {
            OnBackInvokedCallback callback = onBack::run;
            activity.getOnBackInvokedDispatcher().registerOnBackInvokedCallback(
                    OnBackInvokedDispatcher.PRIORITY_DEFAULT, callback);
            return callback;
        }

        static void unregister(Dungeon3DActivity activity, Object callbackObj) {
            if (callbackObj instanceof OnBackInvokedCallback) {
                activity.getOnBackInvokedDispatcher()
                        .unregisterOnBackInvokedCallback((OnBackInvokedCallback) callbackObj);
            }
        }
    }
}
