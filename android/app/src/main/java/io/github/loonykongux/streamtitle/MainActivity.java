package io.github.loonykongux.streamtitle;

import android.annotation.SuppressLint;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Context;
import android.content.Intent;
import android.net.Uri;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.webkit.JavascriptInterface;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.widget.FrameLayout;

import androidx.activity.ComponentActivity;
import androidx.activity.OnBackPressedCallback;
import androidx.core.graphics.Insets;
import androidx.core.view.ViewCompat;
import androidx.core.view.WindowCompat;
import androidx.core.view.WindowInsetsCompat;
import androidx.webkit.WebViewAssetLoader;
import androidx.webkit.WebViewClientCompat;

import org.json.JSONObject;

import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.ConnectException;
import java.net.HttpURLConnection;
import java.net.SocketTimeoutException;
import java.net.URL;
import java.net.UnknownHostException;
import java.nio.charset.StandardCharsets;
import java.util.Iterator;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/**
 * Оболочка приложения: показывает интерфейс из assets/ (HTML/CSS/JS) в WebView
 * и даёт ему «мост» AndroidBridge: запросы к Gemini API, буфер обмена, открытие ссылок.
 * Вся логика и вёрстка — в app/src/main/assets/js.
 */
public class MainActivity extends ComponentActivity {

    private static final String ASSET_HOST = "appassets.androidplatform.net";
    private static final String START_URL = "https://" + ASSET_HOST + "/assets/index.html";
    private static final String API_HOST = "generativelanguage.googleapis.com";
    private static final int BACKGROUND = 0xFF0E1117;

    private final ExecutorService executor = Executors.newFixedThreadPool(2);
    private final Handler mainHandler = new Handler(Looper.getMainLooper());
    private WebView webView;
    private boolean keyboardVisible = false;

    @SuppressLint("SetJavaScriptEnabled")
    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        WindowCompat.setDecorFitsSystemWindows(getWindow(), false);

        FrameLayout root = new FrameLayout(this);
        root.setBackgroundColor(BACKGROUND);
        webView = new WebView(this);
        webView.setBackgroundColor(BACKGROUND);
        root.addView(webView, new FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.MATCH_PARENT));
        setContentView(root);

        // Отступы под статус-бар, навигацию и клавиатуру (приложение рисуется от края до края).
        ViewCompat.setOnApplyWindowInsetsListener(root, (view, insets) -> {
            Insets bars = insets.getInsets(
                    WindowInsetsCompat.Type.systemBars() | WindowInsetsCompat.Type.displayCutout());
            Insets ime = insets.getInsets(WindowInsetsCompat.Type.ime());
            view.setPadding(bars.left, bars.top, bars.right, Math.max(bars.bottom, ime.bottom));
            boolean imeVisible = insets.isVisible(WindowInsetsCompat.Type.ime());
            if (imeVisible != keyboardVisible) {
                keyboardVisible = imeVisible;
                webView.evaluateJavascript(
                        "document.body && document.body.classList.toggle('kb'," + imeVisible + ")", null);
            }
            return WindowInsetsCompat.CONSUMED;
        });

        WebViewAssetLoader assetLoader = new WebViewAssetLoader.Builder()
                .setDomain(ASSET_HOST)
                .addPathHandler("/assets/", new WebViewAssetLoader.AssetsPathHandler(this))
                .build();

        WebSettings settings = webView.getSettings();
        settings.setJavaScriptEnabled(true);
        settings.setDomStorageEnabled(true);
        settings.setAllowFileAccess(false);
        settings.setAllowContentAccess(false);
        settings.setTextZoom(100);
        WebView.setWebContentsDebuggingEnabled(BuildConfig.DEBUG);

        webView.setWebViewClient(new WebViewClientCompat() {
            @Override
            public WebResourceResponse shouldInterceptRequest(WebView view, WebResourceRequest request) {
                return assetLoader.shouldInterceptRequest(request.getUrl());
            }

            @Override
            public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest request) {
                Uri uri = request.getUrl();
                if (ASSET_HOST.equals(uri.getHost())) {
                    return false;
                }
                openExternal(uri.toString());
                return true;
            }
        });
        webView.addJavascriptInterface(new Bridge(), "AndroidBridge");

        // «Назад»: сначала закрываем экраны внутри приложения (настройки, редактор), потом выходим.
        getOnBackPressedDispatcher().addCallback(this, new OnBackPressedCallback(true) {
            @Override
            public void handleOnBackPressed() {
                webView.evaluateJavascript(
                        "(window.__onBack && window.__onBack()) ? 'y' : 'n'",
                        value -> {
                            if (!"\"y\"".equals(value)) {
                                finish();
                            }
                        });
            }
        });

        webView.loadUrl(START_URL);
    }

    @Override
    protected void onDestroy() {
        executor.shutdownNow();
        if (webView != null) {
            webView.removeJavascriptInterface("AndroidBridge");
            webView.destroy();
            webView = null;
        }
        super.onDestroy();
    }

    private void openExternal(String url) {
        try {
            Uri uri = Uri.parse(url);
            if (!"https".equals(uri.getScheme())) {
                return;
            }
            startActivity(new Intent(Intent.ACTION_VIEW, uri));
        } catch (Exception ignored) {
            // Нет браузера или ссылка некорректна — просто ничего не делаем.
        }
    }

    private void deliver(String js) {
        mainHandler.post(() -> {
            if (webView != null) {
                webView.evaluateJavascript(js, null);
            }
        });
    }

    /** HTTP-запрос к Gemini API в фоне; результат возвращается в window.__nativeHttp. */
    private void doHttp(int id, String method, String url, String headersJson, String body) {
        int status = 0;
        String text = "";
        String errorKind = null;
        String errorMessage = "";
        HttpURLConnection conn = null;
        try {
            URL target = new URL(url);
            if (!"https".equals(target.getProtocol()) || !API_HOST.equals(target.getHost())) {
                throw new IOException("Запросы разрешены только к " + API_HOST);
            }
            conn = (HttpURLConnection) target.openConnection();
            conn.setRequestMethod(method);
            conn.setConnectTimeout(15_000);
            conn.setReadTimeout(120_000);
            JSONObject headers = new JSONObject(
                    headersJson == null || headersJson.isEmpty() ? "{}" : headersJson);
            Iterator<String> keys = headers.keys();
            while (keys.hasNext()) {
                String key = keys.next();
                conn.setRequestProperty(key, headers.optString(key));
            }
            if (body != null && !body.isEmpty() && !"GET".equals(method)) {
                byte[] bytes = body.getBytes(StandardCharsets.UTF_8);
                conn.setDoOutput(true);
                conn.setFixedLengthStreamingMode(bytes.length);
                try (OutputStream out = conn.getOutputStream()) {
                    out.write(bytes);
                }
            }
            status = conn.getResponseCode();
            InputStream in = status >= 400 ? conn.getErrorStream() : conn.getInputStream();
            text = in == null ? "" : readAll(in);
        } catch (SocketTimeoutException e) {
            errorKind = "timeout";
        } catch (UnknownHostException | ConnectException e) {
            errorKind = "network";
            errorMessage = "Не удалось подключиться к " + API_HOST + ".";
        } catch (Exception e) {
            errorKind = "network";
            errorMessage = "Сетевая ошибка: " + e.getMessage();
        } finally {
            if (conn != null) {
                conn.disconnect();
            }
        }
        deliver("window.__nativeHttp(" + id + "," + status + "," + JSONObject.quote(text) + ","
                + (errorKind == null ? "null" : JSONObject.quote(errorKind)) + ","
                + JSONObject.quote(errorMessage) + ")");
    }

    private static String readAll(InputStream stream) throws IOException {
        try (InputStream in = stream; ByteArrayOutputStream out = new ByteArrayOutputStream()) {
            byte[] buffer = new byte[8192];
            int n;
            while ((n = in.read(buffer)) != -1) {
                out.write(buffer, 0, n);
            }
            return new String(out.toByteArray(), StandardCharsets.UTF_8);
        }
    }

    /** Методы, доступные из JavaScript как window.AndroidBridge.*. */
    private final class Bridge {
        @JavascriptInterface
        public void httpRequest(int id, String method, String url, String headersJson, String body) {
            executor.execute(() -> doHttp(id, method, url, headersJson, body));
        }

        @JavascriptInterface
        public void copyText(String text) {
            mainHandler.post(() -> {
                ClipboardManager clipboard =
                        (ClipboardManager) getSystemService(Context.CLIPBOARD_SERVICE);
                if (clipboard != null) {
                    clipboard.setPrimaryClip(ClipData.newPlainText("Stream Title Generator", text));
                }
            });
        }

        @JavascriptInterface
        public void openUrl(String url) {
            mainHandler.post(() -> openExternal(url));
        }

        @JavascriptInterface
        public String appVersion() {
            return BuildConfig.VERSION_NAME;
        }
    }
}
