# Conversión separada de vídeo y miniaturas — Diseño

**Fecha:** 2026-12-26
**Estado:** pendiente de aprobación

## 1. Intención y por qué

Hoy al importar un vídeo OSVJ lanza la conversión automática a DXV3
(`schedule_dxv_for` en `app.rs`, llamado desde importación, navegador y carga de
proyecto). La conversión codifica todos los fotogramas en CPU mientras la app
reproduce y repinta, y eso causa el consumo sostenido de un núcleo, los tirones y
la subida de memoria.

Además, los vídeos no muestran miniatura: `MediaCache::thumb` devuelve `None` para
vídeos y `put_thumb` nunca se llama, así que la miniatura solo existiría tras una
primera reproducción, que nunca ocurre.

## 2. Objetivos

1. **Ninguna conversión en directo.** Importar un vídeo solo lo registra. La
   conversión a DXV3 deja de dispararse sola.
2. **Sistema de conversión aparte:** una cola que corre en un proceso hijo
   (`OSVJ.exe --convert-dxv`, ya existente) con prioridad baja, un trabajo a la vez
   y estado visible por archivo (en cola, convirtiendo, listo, error).
3. **Reproducción con lo disponible:** si existe el DXV3 de un vídeo se usa; si
   no, se reproduce el original con el decodificador de streaming actual.
4. **Miniaturas al importar:** un trabajo ligero extrae un fotograma (`-ss 1
   -frames:v 1`, 192×108) en segundo plano y lo guarda en disco
   (`%LOCALAPPDATA%\OSVJ\thumbs`). Las tarjetas de medio la muestran; sin
   miniatura se muestra el icono de tipo.
5. **Reposo en silencio:** sin reproducción ni conversión, la app no repinta en
   bucle.

## 3. No objetivos

- No se cambia el motor de vídeo de reproducción ni la conversión DXV en sí.
- No se cambia el formato `.osvj`.
- No se migra la interfaz aquí; este diseño sirve igual a egui y a la futura UI web.

## 4. Enfoques

| Enfoque | Trade-off |
|---|---|
| A. Hilo dentro de la app | Simple, pero un fallo o un pico de CPU afecta a la reproducción |
| **B. Proceso hijo con cola (recomendado)** | Aislado, con prioridad baja y cancelable; requiere gestionar el proceso y su estado |
| C. Servicio en segundo plano permanente | Máximo aislamiento; demasiado para un programa de escritorio sin instalación |

**Elegido: B.** Usa el `--convert-dxv` que ya existe, sin tocar el códec.

## 5. Decisiones que tomo yo (para revisar)

- La conversión es **manual por defecto**: botón «Convertir a DXV3» en la lista de
  medios y opción de cola «convertir al importar» desactivada.
- La cola se **pausa mientras hay reproducción o grabación activa** y se reanuda al
  parar.
- Miniaturas: un fotograma a 1 s (o el primero si el vídeo dura menos).
- Los DXV3 y miniaturas ya generados se reutilizan (clave por ruta y fecha de
  modificación).

## 6. Preguntas abiertas (tuyas)

1. ¿La conversión debe ser manual (recomendado) o automática al importar?
2. ¿La cola debe pausarse durante la reproducción en directo?
