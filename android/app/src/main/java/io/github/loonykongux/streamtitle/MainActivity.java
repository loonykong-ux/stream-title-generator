package io.github.loonykongux.streamtitle;

import android.annotation.SuppressLint;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.ContentResolver;
import android.content.ContentValues;
import android.content.Context;
import android.content.Intent;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Environment;
import android.provider.MediaStore;
import android.util.Base64;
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
import androidx.activity.result.ActivityResultLauncher;
import androidx.activity.result.contract.ActivityResultContracts;
import androidx.core.content.FileProvider;
import androidx.core.graphics.Insets;
import androidx.core.view.ViewCompat;
import androidx.core.view.WindowCompat;
import androidx.core.view.WindowInsetsCompat;
import androidx.webkit.WebViewAssetLoader;
import androidx.webkit.WebViewClientCompat;

import org.json.JSONObject;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileOutputStream;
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
    private static final String PICTURES_FOLDER = "StreamTitleGenerator";

    private WebView webView;
    private boolean keyboardVisible = false;

    // Сохранение превью на Android 8–9: системный диалог «Сохранить как» (без разрешений).
    private byte[] pendingSaveBytes;
    private ActivityResultLauncher<String> savePngLauncher;
    private ActivityResultLauncher<String> saveJpegLauncher;

    @SuppressLint("SetJavaScriptEnabled")
    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        WindowCompat.setDecorFitsSystemWindows(getWindow(), false);
        savePngLauncher = registerForActivityResult(
                new ActivityResultContracts.CreateDocument("image/png"), this::writePendingImage);
        saveJpegLauncher = registerForActivityResult(
                new ActivityResultContracts.CreateDocument("image/jpeg"), this::writePendingImage);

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
            conn.setReadTimeout(180_000); // Картинки Nano Banana рисуются дольше текста.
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

    // ------------------------------------------------------------------
    // Превью: сохранение в галерею и «Поделиться»
    // ------------------------------------------------------------------

    private void notifySaved(boolean ok, String message) {
        deliver("window.__nativeSaved && window.__nativeSaved(" + ok + "," + JSONObject.quote(message) + ")");
    }

    /** Сохраняет картинку в «Галерея → Pictures/StreamTitleGenerator». */
    private void saveImage(String base64, String mime, String fileName) {
        byte[] bytes;
        try {
            bytes = Base64.decode(base64, Base64.DEFAULT);
        } catch (IllegalArgumentException e) {
            notifySaved(false, "Повреждённые данные картинки");
            return;
        }
        String type = "image/jpeg".equals(mime) ? "image/jpeg" : "image/png";
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) {
            // Android 8–9: системный диалог выбора места, без доступа ко всей памяти.
            pendingSaveBytes = bytes;
            mainHandler.post(() -> {
                if ("image/jpeg".equals(type)) {
                    saveJpegLauncher.launch(fileName);
                } else {
                    savePngLauncher.launch(fileName);
                }
            });
            return;
        }
        executor.execute(() -> {
            ContentResolver resolver = getContentResolver();
            ContentValues values = new ContentValues();
            values.put(MediaStore.Images.Media.DISPLAY_NAME, fileName);
            values.put(MediaStore.Images.Media.MIME_TYPE, type);
            values.put(MediaStore.Images.Media.RELATIVE_PATH,
                    Environment.DIRECTORY_PICTURES + File.separator + PICTURES_FOLDER);
            values.put(MediaStore.Images.Media.IS_PENDING, 1);
            Uri uri = null;
            try {
                uri = resolver.insert(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, values);
                if (uri == null) {
                    throw new IOException("галерея недоступна");
                }
                try (OutputStream out = resolver.openOutputStream(uri)) {
                    if (out == null) {
                        throw new IOException("не удалось открыть файл");
                    }
                    out.write(bytes);
                }
                values.clear();
                values.put(MediaStore.Images.Media.IS_PENDING, 0);
                resolver.update(uri, values, null, null);
                notifySaved(true, "✔ Сохранено в галерею: Pictures/" + PICTURES_FOLDER);
            } catch (Exception e) {
                if (uri != null) {
                    resolver.delete(uri, null, null);
                }
                notifySaved(false, "Не удалось сохранить: " + e.getMessage());
            }
        });
    }

    /** Результат системного диалога «Сохранить как» (Android 8–9). */
    private void writePendingImage(Uri uri) {
        byte[] bytes = pendingSaveBytes;
        pendingSaveBytes = null;
        if (uri == null || bytes == null) {
            return; // Пользователь закрыл диалог.
        }
        executor.execute(() -> {
            try (OutputStream out = getContentResolver().openOutputStream(uri)) {
                if (out == null) {
                    throw new IOException("не удалось открыть файл");
                }
                out.write(bytes);
                notifySaved(true, "✔ Превью сохранено");
            } catch (Exception e) {
                notifySaved(false, "Не удалось сохранить: " + e.getMessage());
            }
        });
    }

    /** Открывает системное окно «Поделиться» с картинкой (YouTube Studio, Telegram и т.д.). */
    private void shareImage(String base64, String mime, String fileName) {
        executor.execute(() -> {
            try {
                byte[] bytes = Base64.decode(base64, Base64.DEFAULT);
                File dir = new File(getCacheDir(), "previews");
                if (!dir.exists() && !dir.mkdirs()) {
                    throw new IOException("нет доступа к временной папке");
                }
                File[] old = dir.listFiles();
                if (old != null) {
                    for (File f : old) {
                        //noinspection ResultOfMethodCallIgnored
                        f.delete();
                    }
                }
                File file = new File(dir, fileName);
                try (FileOutputStream out = new FileOutputStream(file)) {
                    out.write(bytes);
                }
                Uri uri = FileProvider.getUriForFile(this, getPackageName() + ".fileprovider", file);
                String type = "image/jpeg".equals(mime) ? "image/jpeg" : "image/png";
                Intent send = new Intent(Intent.ACTION_SEND)
                        .setType(type)
                        .putExtra(Intent.EXTRA_STREAM, uri)
                        .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
                send.setClipData(ClipData.newRawUri("preview", uri));
                Intent chooser = Intent.createChooser(send, "Поделиться превью");
                mainHandler.post(() -> {
                    try {
                        startActivity(chooser);
                    } catch (Exception e) {
                        notifySaved(false, "Не удалось открыть «Поделиться»");
                    }
                });
            } catch (Exception e) {
                notifySaved(false, "Не удалось подготовить картинку: " + e.getMessage());
            }
        });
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
        public void saveImage(String base64, String mime, String fileName) {
            MainActivity.this.saveImage(base64, mime, fileName);
        }

        @JavascriptInterface
        public void shareImage(String base64, String mime, String fileName) {
            MainActivity.this.shareImage(base64, mime, fileName);
        }

        @JavascriptInterface
        public String appVersion() {
            return BuildConfig.VERSION_NAME;
        }
    }
}
