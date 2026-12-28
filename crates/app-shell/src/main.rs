//! Punto de entrada del ejecutable de OpenSource VJ.
//!
//! Uso:
//!
//! ```text
//! OSVJ.exe                     abre la interfaz
//! OSVJ.exe proyecto.osvj     abre un proyecto
//! OSVJ.exe --selftest          autodiagnóstico sin ventana (genera PNG)
//! OSVJ.exe --version           muestra la versión
//! OSVJ.exe --help              muestra esta ayuda
//! ```

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::path::PathBuf;

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--version" || a == "-V") {
        use std::io::Write as _;
        let _ = writeln!(
            std::io::stdout(),
            "{} {}",
            osvj_app_shell::APP_NAME,
            osvj_app_shell::APP_VERSION
        );
        return Ok(());
    }
    if args.iter().any(|a| a == "--help" || a == "-h") {
        use std::io::Write as _;
        let _ = writeln!(
            std::io::stdout(),
            "OpenSource VJ {}\n\n\
             Uso:\n  OSVJ.exe [proyecto.osvj]\n  OSVJ.exe --selftest\n  OSVJ.exe --convert-dxv entrada.mp4 salida.mov [--fps 60] [--dxt5]\n  OSVJ.exe --version\n  OSVJ.exe --help\n\n\
             Atajos: espacio (reloj), 1-8 (columnas), Esc (parar), Ctrl+S (guardar),\n\
             Ctrl+O (abrir), Ctrl+N (demo), F11 (pantalla completa).",
            osvj_app_shell::APP_VERSION
        );
        return Ok(());
    }

    diagnostics::init();

    if args.iter().any(|a| a == "--convert-dxv") {
        std::process::exit(run_convert(&args));
    }
    if args
        .iter()
        .any(|a| a == "--selftest" || a == "--render-test")
    {
        std::process::exit(osvj_app_shell::selftest::run());
    }
    let startup = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from);

    let mut viewport = eframe::egui::ViewportBuilder::default()
        .with_title(format!(
            "{} {}",
            osvj_app_shell::APP_NAME,
            osvj_app_shell::APP_VERSION
        ))
        .with_app_id("osvj")
        .with_inner_size([1500.0, 940.0])
        .with_min_inner_size([1280.0, 700.0])
        .with_resizable(true);

    // Ventana "Mac Seamless": sin barra de título separada y con transparencia
    // para el fondo continuo de borde a borde (glassmorphic).
    #[cfg(target_os = "macos")]
    {
        viewport = viewport
            .with_fullsize_content_view(true)
            .with_titlebar_shown(false)
            .with_title_shown(false)
            .with_transparent(true);
    }
    #[cfg(not(target_os = "macos"))]
    {
        viewport = viewport.with_decorations(false).with_transparent(true);
    }

    let options = eframe::NativeOptions {
        viewport,
        wgpu_options: osvj_app_shell::wgpu_configuration(),
        ..Default::default()
    };

    eframe::run_native(
        "OSVJ",
        options,
        Box::new(move |cc| Ok(Box::new(osvj_app_shell::OsvjApp::new(cc, startup)))),
    )
}

/// Convierte un vídeo a DXV3 desde la línea de comandos.
///
/// Uso: `OSVJ.exe --convert-dxv entrada.mp4 salida.mov [--fps 60] [--dxt5]`
fn run_convert(args: &[String]) -> i32 {
    let mut positional: Vec<&String> = Vec::new();
    let mut fps = 60.0f32;
    let mut dxt5 = false;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--convert-dxv" => {}
            "--fps" => {
                if let Some(value) = args.get(index + 1).and_then(|v| v.parse::<f32>().ok()) {
                    fps = value.clamp(1.0, 240.0);
                    index += 1;
                }
            }
            "--dxt5" | "--alpha" => dxt5 = true,
            other if !other.starts_with("--") => positional.push(&args[index]),
            _ => {}
        }
        index += 1;
    }
    let (Some(input), Some(output)) = (positional.first(), positional.get(1)) else {
        eprintln!("Uso: OSVJ.exe --convert-dxv entrada.mp4 salida.mov [--fps 60] [--dxt5]");
        return 2;
    };
    let Some(ffmpeg) = video_io::ffmpeg_path() else {
        eprintln!("ffmpeg no encontrado");
        return 3;
    };
    let cancel = std::sync::atomic::AtomicBool::new(false);
    match dxv::convert(
        &ffmpeg,
        std::path::Path::new(input),
        std::path::Path::new(output),
        fps,
        dxt5,
        &cancel,
        |frames| {
            if frames % 60 == 0 {
                println!("{frames} fotogramas");
            }
        },
    ) {
        Ok(summary) => {
            println!(
                "DXV3 OK: {}×{}, {} fotogramas, {} bytes",
                summary.width, summary.height, summary.frames, summary.bytes
            );
            0
        }
        Err(error) => {
            eprintln!("Error: {error}");
            1
        }
    }
}
