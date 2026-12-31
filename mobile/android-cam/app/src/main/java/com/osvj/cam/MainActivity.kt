package com.osvj.cam

import android.Manifest
import android.annotation.SuppressLint
import android.content.pm.PackageManager
import android.os.Bundle
import android.view.WindowManager
import android.webkit.PermissionRequest
import android.webkit.SslErrorHandler
import android.webkit.WebChromeClient
import android.webkit.WebView
import android.webkit.WebViewClient
import android.net.http.SslError
import android.widget.Button
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.Toast
import androidx.activity.result.contract.ActivityResultContracts
import androidx.appcompat.app.AppCompatActivity
import androidx.core.content.ContextCompat

/**
 * OSVJ Cam para Android.
 *
 * Permite conectar al servidor HTTPS/WebRTC local de OSVJ aceptando el certificado
 * autofirmado de red local automáticamente y concediendo acceso directo a las
 * cámaras del dispositivo (trasera, frontal, 720p/1080p, 60fps y linterna).
 */
class MainActivity : AppCompatActivity() {

    private lateinit var urlInput: EditText
    private lateinit var webView: WebView

    private val cameraPermissionLauncher =
        registerForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
            if (!granted) {
                Toast.makeText(this, "Se necesita permiso de cámara para transmitir a OSVJ", Toast.LENGTH_LONG).show()
            }
        }

    @SuppressLint("SetJavaScriptEnabled")
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)

        if (ContextCompat.checkSelfPermission(this, Manifest.permission.CAMERA) != PackageManager.PERMISSION_GRANTED) {
            cameraPermissionLauncher.launch(Manifest.permission.CAMERA)
        }

        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(0xFF090612.toInt())
        }

        val topBar = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            setPadding(16, 24, 16, 12)
        }

        urlInput = EditText(this).apply {
            hint = "https://192.168.1.x:8443/cam?token=..."
            setTextColor(0xFFF8FAFC.toInt())
            setHintTextColor(0xFF94A3B8.toInt())
            layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
        }

        val connectBtn = Button(this).apply {
            text = "Conectar"
            setOnClickListener {
                val url = urlInput.text.toString().trim()
                if (url.startsWith("http://") || url.startsWith("https://")) {
                    webView.loadUrl(url)
                } else {
                    Toast.makeText(this@MainActivity, "Ingresa la URL HTTPS mostrada en OSVJ", Toast.LENGTH_SHORT).show()
                }
            }
        }

        topBar.addView(urlInput)
        topBar.addView(connectBtn)

        webView = WebView(this).apply {
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                0,
                1f,
            )
            settings.javaScriptEnabled = true
            settings.domStorageEnabled = true
            settings.mediaPlaybackRequiresUserGesture = false

            webViewClient = object : WebViewClient() {
                @SuppressLint("WebViewClientOnReceivedSslError")
                override fun onReceivedSslError(view: WebView?, handler: SslErrorHandler?, error: SslError?) {
                    // Permite el certificado TLS autofirmado generado por OSVJ en la red Wi-Fi local.
                    handler?.proceed()
                }
            }

            webChromeClient = object : WebChromeClient() {
                override fun onPermissionRequest(request: PermissionRequest?) {
                    request?.grant(request.resources)
                }
            }
        }

        root.addView(topBar)
        root.addView(webView)
        setContentView(root)
    }

    override fun onDestroy() {
        webView.destroy()
        super.onDestroy()
    }
}
