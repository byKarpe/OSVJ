# OSVJ Cam — App Nativa Android (Kotlin + CameraX + WebRTC)

App compañera oficial para enviar vídeo de baja latencia (~50 ms) desde las cámaras físicas de un teléfono Android hacia **OSVJ** por Wi-Fi local.

## Funciones
- **Multi-lente nativo (CameraX / Camera2):** cámara trasera principal, ultra gran angular y frontal.
- **Control de escena:** cambio de resolución (720p / 1080p), 30/60 fps, linterna/flash y pantalla siempre encendida (`KEEP_SCREEN_ON`).
- **Emparejamiento instantáneo:** escanea o pega la URL HTTPS generada por OSVJ (`Entradas → Cámara Móvil`) y transmite directamente por **WebRTC** al servidor de señalización de OSVJ (`crates/live-inputs/src/mobile_cam.rs`).

## Cómo compilar el APK
1. Abre la carpeta `mobile/android-cam` en **Android Studio (Ladybug / Hedgehog o superior)**.
2. Espera la sincronización de Gradle (Android SDK 35, Kotlin 2.0).
3. Pulsa **Build → Build Bundle(s) / APK(s) → Build APK(s)** o ejecuta:
   ```bash
   ./gradlew assembleDebug
   ```
4. Instala el APK generado en `app/build/outputs/apk/debug/app-debug.apk`.
