//! Autodiagnóstico sin ventana: compone la demo, aplica efectos y guarda PNG.
//!
//! Se ejecuta con `OSVJ.exe --selftest`. Sirve para comprobar que el motor
//! gráfico funciona en una máquina sin abrir la interfaz y para revisar el
//! resultado visual (composición, efectos, generadores y cortes de salida).

use crate::app::APP_VERSION;
use crate::engine::{self, Runtime};
use crate::media_cache::MediaBank;
use project_model::{BuiltinVisual, Composition, MediaSource, SliceConfig};
use render_graph::Frame;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Ejecuta el autodiagnóstico y devuelve el código de salida del proceso.
pub fn run() -> i32 {
    diagnostics::init();
    let mut report = String::new();
    report.push_str(&format!("OpenSource VJ {APP_VERSION} — autodiagnóstico\n"));
    let mut ok = true;

    let mut comp = Composition::demo();
    comp.normalize();
    for layer in &mut comp.layers {
        layer.transition.duration = 0.0;
    }
    let mut bank = MediaBank::new((960, 540));
    let mut runtime = Runtime::new(comp.layers.len());
    let now = Instant::now();

    for layer in 0..comp.layers.len() {
        if comp.layers[layer].clips[0].is_some() {
            if let Some(err) = engine::activate(&comp, &mut runtime, &mut bank, layer, 0, now) {
                report.push_str(&format!("error activando capa {}: {err}\n", layer + 1));
                ok = false;
            }
        }
    }

    // Efectos activos en la capa superior para ejercitar el camino completo.
    comp.layers[0].effects[0] = project_model::EffectConfig {
        kind: project_model::EffectKind::Saturation,
        enabled: true,
        amount: 0.72,
        amount2: 0.5,
        plugin: None,
    };
    comp.layers[1].effects[1] = project_model::EffectConfig {
        kind: project_model::EffectKind::Pixelate,
        enabled: true,
        amount: 0.35,
        amount2: 0.5,
        plugin: None,
    };
    comp.layers[1].mask = project_model::MaskConfig {
        shape: project_model::MaskShape::Ellipse,
        size: 0.8,
        feather: 0.2,
        invert: false,
        x: 0.5,
        y: 0.5,
    };

    let mut frame = Frame::black(960, 540);
    engine::compose(&comp, &runtime, &bank, now, 0.0, &mut frame);

    let (non_black, distinct) = stats(&frame);
    report.push_str(&format!(
        "composición: {}×{}, píxeles no negros: {:.1}%, colores distintos: {}\n",
        frame.width,
        frame.height,
        non_black * 100.0,
        distinct
    ));
    if non_black < 0.05 {
        report.push_str("FALLO: la composición sale prácticamente en negro\n");
        ok = false;
    }
    if distinct < 32 {
        report.push_str("FALLO: la composición no tiene variedad de color\n");
        ok = false;
    }

    // Salida con dos cortes: pantalla completa + recorte lateral.
    let (output_width, output_height) = {
        let output = &mut comp.outputs[0];
        output.test_pattern = false;
        output.effect = Some(project_model::EffectConfig {
            kind: project_model::EffectKind::Saturation,
            enabled: true,
            amount: 0.65,
            amount2: 0.5,
            plugin: None,
        });
        output.slices = vec![
            SliceConfig {
                name: "Izquierda".to_owned(),
                enabled: true,
                src: [0.0, 0.0, 0.5, 1.0],
                dst: [0.0, 0.0, output.width as f32 * 0.55, output.height as f32],
                opacity: 1.0,
                softness: 0.0,
                warp: [0.0; 8],
                shape: project_model::SliceShape::Rect,
                corner: 0.0,
            },
            SliceConfig {
                name: "Derecha".to_owned(),
                enabled: true,
                src: [0.5, 0.0, 0.5, 1.0],
                dst: [
                    output.width as f32 * 0.55,
                    0.0,
                    output.width as f32 * 0.45,
                    output.height as f32,
                ],
                opacity: 0.85,
                softness: 0.08,
                warp: [0.0, 0.0, -0.06, 0.0, 0.06, 0.0, 0.0, 0.0],
                shape: project_model::SliceShape::Rect,
                corner: 0.0,
            },
        ];
        (output.width, output.height)
    };
    let mut canvases = Vec::new();
    engine::render_outputs(&comp, &frame, &mut canvases);
    if let Some(canvas) = canvases.first() {
        report.push_str(&format!(
            "salida: {}×{} (esperado {}×{})\n",
            canvas.width, canvas.height, output_width, output_height
        ));
        if canvas.width != output_width || canvas.height != output_height {
            report.push_str("FALLO: el tamaño de la salida no coincide\n");
            ok = false;
        }
        let (non_black, _) = stats(canvas);
        if non_black < 0.05 {
            report.push_str("FALLO: la salida está en negro\n");
            ok = false;
        }
    } else {
        report.push_str("FALLO: no se generó ninguna salida\n");
        ok = false;
    }

    let dir = PathBuf::from("dist");
    if let Err(err) = std::fs::create_dir_all(&dir) {
        report.push_str(&format!("FALLO: no se pudo crear dist: {err}\n"));
        return finish(report, false);
    }

    if let Err(err) = save_png(&frame, &dir.join("selftest-composicion.png")) {
        report.push_str(&format!("FALLO guardando composición: {err}\n"));
        ok = false;
    }
    if let Some(canvas) = canvases.first()
        && let Err(err) = save_png(canvas, &dir.join("selftest-salida.png"))
    {
        report.push_str(&format!("FALLO guardando salida: {err}\n"));
        ok = false;
    }

    // Composición en GPU comparada con la referencia de CPU.
    match crate::gpu::GpuComposer::headless() {
        Some((mut gpu, name)) => {
            let layers = engine::prepare_layers(&comp, &runtime, &bank, now, 0.0, true);
            gpu.compose(&layers, false, (frame.width, frame.height));
            match gpu.readback() {
                Some(gpu_frame) => {
                    let diff = max_channel_diff(&gpu_frame, &frame);
                    report.push_str(&format!("GPU: {name} · diferencia máxima vs CPU: {diff}\n"));
                    if let Err(err) = save_png(&gpu_frame, &dir.join("selftest-gpu.png")) {
                        report.push_str(&format!("FALLO guardando GPU: {err}\n"));
                        ok = false;
                    }
                    if diff > 8 {
                        report.push_str("FALLO: la composición GPU difiere demasiado de la CPU\n");
                        ok = false;
                    }
                }
                None => {
                    report.push_str("FALLO: la GPU no devolvió la composición\n");
                    ok = false;
                }
            }
        }
        None => report.push_str("GPU: no disponible (se usa composición en CPU)\n"),
    }

    // Hoja de contactos de todos los generadores.
    let kinds = BuiltinVisual::all();
    let cell_w = 240;
    let cell_h = 135;
    let columns = 4u32;
    let rows = (kinds.len() as u32).div_ceil(columns);
    let mut sheet = Frame::black(cell_w * columns, cell_h * rows);
    for (index, kind) in kinds.iter().enumerate() {
        let thumb = media_library::generate_builtin(*kind, cell_w, cell_h, 1.4);
        let x = (index as u32 % columns) * cell_w;
        let y = (index as u32 / columns) * cell_h;
        blit_into(&mut sheet, &thumb, x, y);
    }
    if let Err(err) = save_png(&sheet, &dir.join("selftest-generadores.png")) {
        report.push_str(&format!("FALLO guardando generadores: {err}\n"));
        ok = false;
    }

    // Espectro reactivo: con bandas altas debe dibujar barras.
    let spectrum = media_library::generate_builtin_with_bands(
        BuiltinVisual::Spectrum,
        640,
        360,
        2.0,
        &[0.9, 0.7, 0.55, 0.4, 0.32, 0.24, 0.18, 0.12],
    );
    let (spectrum_non_black, spectrum_colors) = stats(&spectrum);
    report.push_str(&format!(
        "espectro: píxeles no negros: {:.1}%, colores distintos: {}\n",
        spectrum_non_black * 100.0,
        spectrum_colors
    ));
    if spectrum_non_black < 0.05 || spectrum_colors < 16 {
        report.push_str("FALLO: el generador de espectro no dibuja barras\n");
        ok = false;
    }
    if let Err(err) = save_png(&spectrum, &dir.join("selftest-espectro.png")) {
        report.push_str(&format!("FALLO guardando espectro: {err}\n"));
        ok = false;
    }

    // Grabación real a MP4 (se omite si no hay ffmpeg en el sistema).
    if video_io::is_available() {
        let record_path = dir.join("selftest-grabacion.mp4");
        let mut recorder = recording::Recorder::new();
        match recorder.start(&record_path, 320, 180, 30.0) {
            Ok(()) => {
                for _ in 0..14 {
                    if let Err(err) = recorder.push(&spectrum) {
                        report.push_str(&format!("FALLO grabando frames: {err}\n"));
                        ok = false;
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(35));
                }
                match recorder.stop() {
                    Some(path) => {
                        let size = std::fs::metadata(&path).map_or(0, |m| m.len());
                        report.push_str(&format!(
                            "grabación: {} frames, {} bytes en {}\n",
                            recorder.frames(),
                            size,
                            path.display()
                        ));
                        if size < 1024 {
                            report.push_str("FALLO: el MP4 de prueba está vacío\n");
                            ok = false;
                        }
                    }
                    None => {
                        report.push_str(&format!(
                            "FALLO: ffmpeg no generó el MP4 ({})\n",
                            recorder.error().unwrap_or("sin detalle")
                        ));
                        ok = false;
                    }
                }
            }
            Err(err) => {
                report.push_str(&format!("FALLO: no se pudo iniciar la grabación: {err}\n"));
                ok = false;
            }
        }
    } else {
        report.push_str("grabación: omitida (ffmpeg no disponible)\n");
    }

    report.push_str(&format!(
        "medios en biblioteca: {} · clips: {} · decodificados: {}\n",
        comp.media.len(),
        comp.clip_count(),
        bank.decoded_count()
    ));
    report.push_str(if ok {
        "RESULTADO: OK\n"
    } else {
        "RESULTADO: CON FALLOS\n"
    });

    finish(report, ok)
}

fn finish(report: String, ok: bool) -> i32 {
    use std::io::Write as _;
    // El ejecutable de release usa el subsistema de Windows: stdout puede no existir.
    // Nunca dejamos que un fallo de consola aborte el autodiagnóstico.
    let mut stdout = std::io::stdout();
    let _ = stdout.write_all(report.as_bytes());
    let _ = stdout.flush();
    let _ = std::fs::write("dist/selftest.txt", &report);
    log::info!(
        "autodiagnóstico terminado: {}",
        if ok { "ok" } else { "fallos" }
    );
    if ok { 0 } else { 1 }
}

fn stats(frame: &Frame) -> (f32, usize) {
    let mut non_black = 0usize;
    let mut colors = std::collections::HashSet::new();
    for pixel in frame.data.chunks_exact(4) {
        let sum = u32::from(pixel[0]) + u32::from(pixel[1]) + u32::from(pixel[2]);
        if sum > 24 {
            non_black += 1;
        }
        if colors.len() < 4096 {
            colors.insert(
                (u32::from(pixel[0]) << 16) | (u32::from(pixel[1]) << 8) | u32::from(pixel[2]),
            );
        }
    }
    (
        non_black as f32 / frame.pixels().max(1) as f32,
        colors.len(),
    )
}

/// Diferencia máxima por canal entre dos frames del mismo tamaño.
fn max_channel_diff(a: &Frame, b: &Frame) -> u8 {
    if a.width != b.width || a.height != b.height {
        return u8::MAX;
    }
    a.data
        .iter()
        .zip(b.data.iter())
        .map(|(x, y)| x.abs_diff(*y))
        .max()
        .unwrap_or(0)
}

fn save_png(frame: &Frame, path: &std::path::Path) -> Result<(), String> {
    image::save_buffer(
        path,
        &frame.data,
        frame.width,
        frame.height,
        image::ColorType::Rgba8,
    )
    .map_err(|e| e.to_string())
}

fn blit_into(dst: &mut Frame, src: &Frame, x: u32, y: u32) {
    for row in 0..src.height {
        let dy = y + row;
        if dy >= dst.height {
            break;
        }
        for col in 0..src.width {
            let dx = x + col;
            if dx >= dst.width {
                break;
            }
            let si = ((row * src.width + col) * 4) as usize;
            let di = ((dy * dst.width + dx) * 4) as usize;
            dst.data[di..di + 4].copy_from_slice(&src.data[si..si + 4]);
        }
    }
}

/// Comprueba que la demo referencia medios válidos (usado en tests).
#[must_use]
pub fn demo_sources_are_valid() -> bool {
    Composition::demo()
        .layers
        .iter()
        .flat_map(|l| l.clips.iter().flatten())
        .all(|clip| match &clip.source {
            MediaSource::Builtin(_) => true,
            other => other.is_available(),
        })
}
