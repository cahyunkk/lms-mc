package id.mulaiusaha.entrepreneurworld;

import android.app.Activity;
import android.content.Intent;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.util.Log;
import android.view.View;
import android.view.WindowManager;
import android.webkit.ConsoleMessage;
import android.webkit.RenderProcessGoneDetail;
import android.webkit.ValueCallback;
import android.webkit.WebChromeClient;
import android.webkit.WebResourceError;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.TextView;

import java.io.ByteArrayInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import java.util.HashMap;
import java.util.Map;

/**
 * Entrepreneur World Android: shell LMS demo lokal + game WASM yang sama
 * dengan versi web/EXE. Tanpa akun Minecraft.
 *
 * Asset TIDAK dimuat dari file:///android_asset: fetch() di WebView
 * menolak skema file ("URL scheme file is not supported"), sehingga
 * fetch("game.wasm") di index.html gagal/menggantung dan overlay
 * loading tidak pernah hilang. Sebagai gantinya asset disajikan dari
 * origin https virtual https://appassets.androidplatform.net/assets/
 * lewat shouldInterceptRequest (pola WebViewAssetLoader, tanpa
 * dependensi AndroidX), dengan MIME application/wasm agar
 * WebAssembly.compileStreaming di mq_js_bundle diterima. Origin https
 * yang stabil juga membuat localStorage/IndexedDB (progres demo,
 * cache asset/skin lokal) bekerja normal.
 */
public class MainActivity extends Activity {
    private static final String TAG = "EntrepreneurWorld";
    private static final int PILIH_BERKAS = 9001;
    private static final String HOST_ASSET = "appassets.androidplatform.net";
    private static final String URL_AWAL =
            "https://" + HOST_ASSET + "/assets/index.html";
    private WebView web;
    private ValueCallback<Uri[]> berkasCallback;
    private boolean halamanGalat;

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        try {
            web = new WebView(this);
        } catch (Throwable t) {
            // Android System WebView hilang/rusak: tampilkan penyebab,
            // jangan crash / layar hitam.
            tampilGalatNative("Android System WebView tidak tersedia di HP ini ("
                    + t.getMessage() + "). Perbarui/aktifkan Android System "
                    + "WebView dan Chrome di Play Store, lalu buka lagi.");
            return;
        }
        WebSettings s = web.getSettings();
        s.setJavaScriptEnabled(true);
        s.setDomStorageEnabled(true);
        s.setDatabaseEnabled(true);
        // Asset lewat https virtual; file:// tidak dipakai sama sekali.
        s.setAllowFileAccess(false);
        s.setAllowContentAccess(true); // pemilih berkas importer (content://)
        s.setMediaPlaybackRequiresUserGesture(false);
        s.setLoadWithOverviewMode(true);
        s.setUseWideViewPort(true);
        s.setTextZoom(100);
        s.setMixedContentMode(WebSettings.MIXED_CONTENT_NEVER_ALLOW);
        if (Build.VERSION.SDK_INT >= 23) {
            s.setOffscreenPreRaster(true);
        }
        if (Build.VERSION.SDK_INT >= 26) {
            s.setSafeBrowsingEnabled(true);
        }
        web.setWebViewClient(new WebViewClient() {
            @Override
            public WebResourceResponse shouldInterceptRequest(
                    WebView view, WebResourceRequest request) {
                return sajikanAsset(request.getUrl());
            }

            @Override
            public boolean shouldOverrideUrlLoading(
                    WebView view, WebResourceRequest request) {
                Uri url = request.getUrl();
                if (HOST_ASSET.equals(url.getHost())) {
                    halamanGalat = false;
                    return false;
                }
                // Tautan luar tidak dibuka di dalam game.
                Log.w(TAG, "Navigasi luar diblokir: " + url);
                return true;
            }

            @Override
            public void onReceivedError(WebView view, WebResourceRequest request,
                    WebResourceError error) {
                Log.e(TAG, "WebView error " + error.getErrorCode() + " "
                        + error.getDescription() + " @ " + request.getUrl());
                if (request.isForMainFrame() && !halamanGalat) {
                    tampilGalatWeb("Halaman game gagal dimuat: "
                            + error.getDescription() + " (kode "
                            + error.getErrorCode() + ").");
                }
            }

            @Override
            public void onReceivedHttpError(WebView view,
                    WebResourceRequest request, WebResourceResponse response) {
                Log.e(TAG, "WebView HTTP " + response.getStatusCode()
                        + " @ " + request.getUrl());
                if (request.isForMainFrame() && !halamanGalat) {
                    tampilGalatWeb("Halaman game gagal dimuat: HTTP "
                            + response.getStatusCode() + " untuk "
                            + request.getUrl().getPath() + ".");
                }
            }

            @Override
            public boolean onRenderProcessGone(WebView view,
                    RenderProcessGoneDetail detail) {
                Log.e(TAG, "Render process gone, crash=" + detail.didCrash());
                if (web != null) {
                    web.destroy();
                    web = null;
                }
                tampilGalatNative("Proses tampilan WebView berhenti"
                        + (detail.didCrash() ? " (crash)" : " (kehabisan memori)")
                        + ". Tutup aplikasi lain, lalu tekan COBA LAGI.");
                return true;
            }
        });
        web.setWebChromeClient(new WebChromeClient() {
            @Override
            public boolean onConsoleMessage(ConsoleMessage pesan) {
                Log.i(TAG, "JS " + pesan.messageLevel() + ": " + pesan.message()
                        + " (" + pesan.sourceId() + ":" + pesan.lineNumber() + ")");
                return true;
            }

            // Pemilih berkas importer lokal: asset Minecraft
            // (Milestone 9, .jar/.zip) dan skin karakter (Milestone
            // 11, PNG/zip/.mcpack, boleh banyak berkas). Berkas milik
            // pengguna sendiri hanya dibaca WebView di HP ini dan
            // disimpan di IndexedDB lokal, tidak diunggah.
            @Override
            public boolean onShowFileChooser(WebView view,
                    ValueCallback<Uri[]> callback,
                    FileChooserParams params) {
                if (berkasCallback != null) {
                    berkasCallback.onReceiveValue(null);
                }
                berkasCallback = callback;
                Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT);
                intent.addCategory(Intent.CATEGORY_OPENABLE);
                intent.setType("*/*");
                intent.putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true);
                intent.putExtra(Intent.EXTRA_MIME_TYPES, new String[] {
                    "image/png", "application/java-archive",
                    "application/zip", "application/octet-stream"});
                try {
                    startActivityForResult(intent, PILIH_BERKAS);
                    return true;
                } catch (Exception e) {
                    berkasCallback = null;
                    return false;
                }
            }
        });
        setContentView(web);
        sembunyiBar();
        if (savedInstanceState == null) {
            web.loadUrl(URL_AWAL);
        } else {
            web.restoreState(savedInstanceState);
        }
    }

    /** Sajikan https://appassets.../assets/<path> dari folder assets APK. */
    private WebResourceResponse sajikanAsset(Uri url) {
        if (!HOST_ASSET.equals(url.getHost())) {
            return null; // bukan asset kita: biarkan WebView menangani
        }
        String path = url.getPath() == null ? "" : url.getPath();
        if (!path.startsWith("/assets/")) {
            return galatAsset(404, "Tidak ada asset di " + path);
        }
        String nama = Uri.decode(path.substring("/assets/".length()));
        if (nama.isEmpty() || nama.contains("..") || nama.startsWith("/")) {
            return galatAsset(403, "Jalur asset tidak valid: " + path);
        }
        try {
            InputStream isi = getAssets().open(nama);
            Map<String, String> header = new HashMap<>();
            header.put("Cache-Control", "no-store");
            header.put("Access-Control-Allow-Origin", "*");
            return new WebResourceResponse(mimeUntuk(nama), "UTF-8",
                    200, "OK", header, isi);
        } catch (IOException e) {
            Log.e(TAG, "Asset tidak ditemukan: " + nama, e);
            return galatAsset(404, "Asset tidak ditemukan di APK: " + nama);
        }
    }

    private WebResourceResponse galatAsset(int kode, String pesan) {
        Map<String, String> header = new HashMap<>();
        header.put("Cache-Control", "no-store");
        return new WebResourceResponse("text/plain", "UTF-8", kode,
                kode == 404 ? "Not Found" : "Forbidden", header,
                new ByteArrayInputStream(pesan.getBytes(StandardCharsets.UTF_8)));
    }

    private static String mimeUntuk(String nama) {
        String n = nama.toLowerCase();
        if (n.endsWith(".wasm")) return "application/wasm";
        if (n.endsWith(".html")) return "text/html";
        if (n.endsWith(".js")) return "text/javascript";
        if (n.endsWith(".css")) return "text/css";
        if (n.endsWith(".json")) return "application/json";
        if (n.endsWith(".png")) return "image/png";
        if (n.endsWith(".jpg") || n.endsWith(".jpeg")) return "image/jpeg";
        if (n.endsWith(".svg")) return "image/svg+xml";
        if (n.endsWith(".txt")) return "text/plain";
        return "application/octet-stream";
    }

    private void tampilGalatWeb(String pesan) {
        if (web == null) {
            tampilGalatNative(pesan);
            return;
        }
        halamanGalat = true;
        String html = "<!DOCTYPE html><html lang=\"id\"><head><meta charset=\"utf-8\">"
                + "<meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">"
                + "<style>body{margin:0;background:#0f0a1a;color:#fff;"
                + "font-family:system-ui,sans-serif;display:flex;align-items:center;"
                + "justify-content:center;min-height:100vh;padding:20px;box-sizing:border-box}"
                + ".kotak{max-width:520px;background:#1d1430;border:4px solid #5d9b2f;"
                + "padding:24px;text-align:center}a{display:inline-block;background:#3f6b1c;"
                + "color:#fff;border:3px solid #7bc043;padding:12px 22px;font-weight:700;"
                + "text-decoration:none}</style></head><body><div class=\"kotak\">"
                + "<h1>ENTREPRENEUR WORLD</h1><p>" + pesan + "</p>"
                + "<p><a href=\"" + URL_AWAL + "\">COBA LAGI</a></p>"
                + "</div></body></html>";
        web.loadDataWithBaseURL(URL_AWAL, html, "text/html", "UTF-8", null);
    }

    private void tampilGalatNative(String pesan) {
        LinearLayout layout = new LinearLayout(this);
        layout.setOrientation(LinearLayout.VERTICAL);
        layout.setPadding(48, 48, 48, 48);
        TextView teks = new TextView(this);
        teks.setText("ENTREPRENEUR WORLD\n\n" + pesan);
        teks.setTextSize(17);
        layout.addView(teks);
        Button tombol = new Button(this);
        tombol.setText("COBA LAGI");
        tombol.setOnClickListener(v -> recreate());
        layout.addView(tombol);
        setContentView(layout);
    }

    private void sembunyiBar() {
        getWindow().getDecorView().setSystemUiVisibility(
            View.SYSTEM_UI_FLAG_FULLSCREEN
                | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION
                | View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY
                | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN
                | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION
                | View.SYSTEM_UI_FLAG_LAYOUT_STABLE);
    }

    @Override
    protected void onActivityResult(int requestCode, int resultCode, Intent data) {
        super.onActivityResult(requestCode, resultCode, data);
        if (requestCode == PILIH_BERKAS && berkasCallback != null) {
            Uri[] hasil = null;
            if (resultCode == RESULT_OK && data != null) {
                if (data.getClipData() != null && data.getClipData().getItemCount() > 0) {
                    hasil = new Uri[data.getClipData().getItemCount()];
                    for (int i = 0; i < hasil.length; i++) {
                        hasil[i] = data.getClipData().getItemAt(i).getUri();
                    }
                } else if (data.getData() != null) {
                    hasil = new Uri[] {data.getData()};
                }
            }
            berkasCallback.onReceiveValue(hasil);
            berkasCallback = null;
        }
    }

    @Override
    public void onWindowFocusChanged(boolean hasFocus) {
        super.onWindowFocusChanged(hasFocus);
        if (hasFocus) sembunyiBar();
    }

    @Override
    protected void onSaveInstanceState(Bundle outState) {
        super.onSaveInstanceState(outState);
        if (web != null) web.saveState(outState);
    }

    @Override
    protected void onDestroy() {
        if (web != null) {
            web.destroy();
            web = null;
        }
        super.onDestroy();
    }

    @Override
    public void onBackPressed() {
        if (web != null && web.canGoBack()) {
            web.goBack();
        } else {
            super.onBackPressed();
        }
    }
}
