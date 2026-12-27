# Interfaz de flujo tipo Resolume Arena — Diseño

**Fecha:** 2026-12-21
**Estado:** enfoque B y decisiones de la sección 7 aprobados; pendiente la pregunta 2 de la sección 8

## 1. Intención y por qué

OSVJ debe trabajar como un VJ de Resolume Arena: el usuario reconoce dónde está
cada cosa, cómo se disparan los clips y qué ve antes de sacarlo a la salida.
Hoy la interfaz se parece más a un panel de herramientas genérico, y hay partes
que no se entienden o no hacen lo que parece.

## 2. Objetivos

1. **Mismo modelo de trabajo:** capas como filas, columnas como disparadores,
   celdas de clip, previa y en vivo separadas, inspector de la capa o clip
   seleccionado, y navegador de medios a la izquierda.
2. **Mismo orden de lectura:** de izquierda a derecha, navegador → composición →
   previa/en vivo; de arriba abajo, transporte → rejilla → capas.
3. **Nombres y textos claros en español,** sin jerga interna de egui ni del
   proyecto.
4. **Identidad propia de OSVJ:** paleta naranja actual, iconografía propia y
   tipografía del diseño 0.8. Sin copiar logotipos, iconos, colores ni textos de
   Resolume.

## 3. No objetivos

- No se cambia el motor de vídeo, la conversión DXV, la grabación ni las salidas.
- No se cambia el formato `.osvj` ni los ajustes existentes (`serde(default)`).
- No se afirma compatibilidad con Resolume en la interfaz ni en la documentación
  (SPEC §120).
- No se añaden funciones nuevas de mezcla, efectos o automatización que Resolume
  tenga y OSVJ no; primero se alinea lo que ya existe.

## 4. Anti-objetivos

- Una copia píxel a píxel de la interfaz de Resolume.
- Un cambio de flujo que obligue a reaprender los atajos de 0.7 sin aviso
  (`1`–`8` disparan columnas, `Espacio` reloj, `B` negro, `Esc` parar).

## 5. Restricciones

- Windows x64, doble clic, `ffmpeg` dentro de `dist\ffmpeg`, sin consola.
- Nada se reproduce al arrancar.
- Textos y documentación en español.
- Versión objetivo: pendiente de decidir (ver §8).

## 6. Enfoques

| Enfoque | Qué cambia | Trade-off |
|---|---|---|
| A. Retoque visual | Solo colores, textos y espaciado | Rápido, pero no resuelve el modelo: las capas siguen debajo de la rejilla |
| **B. Disposición tipo Resolume** (recomendado) | Capas como filas, columnas como disparadores, previa/en vivo y navegador en su sitio; textos y atajos revisados | Cambia la organización visible; hay que migrar ajustes de disposición |
| C. Reescritura de la capa de interfaz | Nueva interfaz desde cero | Máximo control, pero alto riesgo y mucho tiempo |

**Elegido: B.** Mantiene el motor y los datos, y ataca lo que se entiende mal:
la organización, no solo el estilo.

## 7. Decisiones que tomo yo (para revisar)

- Las capas pasan a filas horizontales y las columnas a la cuadrícula vertical,
  como en el flujo de Resolume. Hoy la rejilla va en columnas numeradas y las
  capas van en tarjetas debajo.
- El navegador se queda a la izquierda, con «Equipo», «Recientes» y «Medios».
- El inspector abre como popup anclado, no como bloque fijo.
- Los atajos de 0.7 se conservan tal cual.

## 8. Preguntas abiertas (tuyas)

1. ¿Qué te confunde hoy al abrir OSVJ frente a Resolume? Los momentos concretos
   guían el orden de trabajo.
2. ¿Esto sustituye al plan 0.8 o se hace después de cerrar 0.8?
3. ¿Queda aprobado el enfoque B con las decisiones de la sección 7?

## 9. Lo que queda al implementador

- Orden de las tareas según las respuestas de la sección 8.
- Migración de la disposición guardada en `settings.json`.
- Qué atajos nuevos hacen falta, si los hay.
