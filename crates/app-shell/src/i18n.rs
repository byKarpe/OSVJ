//! Localización ES/EN de la interfaz.
//!
//! `t("...")` traduce literales estáticos y devuelve `&'static str` para no
//! cambiar los tipos de las APIs de egui. `trf!` traduce cadenas formateadas
//! mediante `tr(&format!(...))`. El idioma vive en un atómico global y se
//! persiste en los ajustes de la aplicación.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

/// Idiomas disponibles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    /// Español (por defecto).
    #[default]
    Es,
    /// English.
    En,
}

impl Language {
    /// Detecta el idioma del sistema o de las variables de entorno.
    #[must_use]
    pub fn detect() -> Self {
        for variable in ["OSVJ_LANG", "LC_ALL", "LC_MESSAGES", "LANG"] {
            if let Ok(value) = std::env::var(variable) {
                let lower = value.trim().to_ascii_lowercase();
                if lower.starts_with("es") {
                    return Self::Es;
                }
                if lower.starts_with("en") {
                    return Self::En;
                }
            }
        }
        if let Some(locale) = sys_locale::get_locale() {
            if locale.to_ascii_lowercase().starts_with("es") {
                return Self::Es;
            }
            if locale.to_ascii_lowercase().starts_with("en") {
                return Self::En;
            }
        }
        Self::Es
    }

    /// Código corto para la interfaz (`ES` / `EN`).
    #[must_use]
    pub const fn badge(self) -> &'static str {
        match self {
            Self::Es => "ES",
            Self::En => "EN",
        }
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

/// Idioma activo.
#[must_use]
pub fn language() -> Language {
    match CURRENT.load(Ordering::Relaxed) {
        1 => Language::En,
        _ => Language::Es,
    }
}

/// Cambia el idioma activo.
pub fn set_language(lang: Language) {
    CURRENT.store(
        match lang {
            Language::Es => 0,
            Language::En => 1,
        },
        Ordering::Relaxed,
    );
}

/// Traducciones exactas ES→EN.
const EN: &[(&str, &str)] = &[
    ("¿Cómo querés trabajar?", "How do you want to work?"),
    ("¿Convertir vídeos a DXV3?", "Convert videos to DXV3?"),
    ("· Capa", "· Layer"),
    (
        "(720 recomendado · 0 = original)",
        "(720 recommended · 0 = original)",
    ),
    (
        "). El catálogo integrado sigue disponible.",
        "). The built-in catalog is still available.",
    ),
    ("● Grabar", "● Record"),
    ("1 compás", "1 bar"),
    (
        "1. Importa con «Importar», arrastra ficheros o escribe en «Buscar en el equipo» para encontrar medios sin abrir carpetas.",
        "1. Import with «Import», drag files or type in «Search computer» to find media without opening folders.",
    ),
    (
        "10. En «Salida / Mapeo» crea cortes (rectángulo, elipse o esquinas redondeadas) y abre la salida.",
        "10. In «Output / Mapping» create slices (rectangle, ellipse or rounded corners) and open the output.",
    ),
    (
        "11. Los vídeos que no son DXV3 se usan tal cual; conviértelos a DXV3 desde el clic derecho del medio o en Ajustes → Convertidor DXV3.",
        "11. Videos that are not DXV3 are used as is; convert them to DXV3 from the media right-click menu or in Settings → DXV3 converter.",
    ),
    ("2 compases", "2 bars"),
    (
        "2. La lista «Biblioteca» muestra los medios añadidos; doble clic para colocarlos en la celda activa.",
        "2. The «Library» list shows added media; double-click to place them in the active cell.",
    ),
    (
        "3. Las capas están en la franja sobre la rejilla: volumen, mezcla, crossfader y «Detalles…» para lo avanzado.",
        "3. Layers are in the strip above the grid: volume, blend, crossfader and «Details…» for advanced options.",
    ),
    (
        "4. El thumbnail de una celda lanza el clip; la franja del nombre solo lo selecciona para Preview.",
        "4. A cell thumbnail launches the clip; the name strip only selects it for Preview.",
    ),
    (
        "5. Las teclas 1–8 disparan columnas completas; el reloj arranca con Espacio (nada suena solo).",
        "5. Keys 1–8 launch full columns; the clock starts with Space (nothing plays on its own).",
    ),
    (
        "6. La pestaña «Composición» muestra composición, preview y en vivo en paralelo; la barra inferior indica CPU, RAM, FPS y GPU.",
        "6. The «Composition» tab shows composition, preview and live side by side; the bottom bar shows CPU, RAM, FPS and GPU.",
    ),
    (
        "7. Activa Transición y LFO en la capa seleccionada para fundidos y modulación al BPM.",
        "7. Enable Transition and LFO on the selected layer for fades and BPM modulation.",
    ),
    (
        "8. «Auto» dispara columnas solo cada N beats; «Negro» hace un apagón instantáneo.",
        "8. «Auto» triggers columns automatically every N beats; «Blackout» does an instant blackout.",
    ),
    (
        "9. En «Preview / En vivo» abre la composición en otro monitor con su selector de pantalla.",
        "9. In «Preview / Live» open the composition on another monitor with its screen selector.",
    ),
    ("a la\n          v", "to v"),
    ("Abierto", "Open"),
    ("Abierto en ventana", "Open in window"),
    (
        "Abre la salida seleccionada en una ventana aparte (F = pantalla completa)",
        "Open the selected output in a separate window (F = fullscreen)",
    ),
    ("Abre otra carpeta.", "Open another folder."),
    ("Abrir carpeta", "Open folder"),
    ("Abrir carpeta de datos", "Open data folder"),
    ("Abrir carpeta de medios…", "Open media folder…"),
    ("Abrir carpeta seleccionada", "Open selected folder"),
    ("Abrir GitHub", "Open GitHub"),
    ("Abrir la ayuda rápida", "Open quick help"),
    ("Abrir proyecto", "Open project"),
    ("Abrir proyecto…", "Open project…"),
    ("Abrir ventana", "Open window"),
    ("Abrir ventana en vivo", "Open live window"),
    ("Abrir…", "Open…"),
    ("Aceptar", "OK"),
    ("Aclarar", "Lighten"),
    ("Activa o añade un corte", "Enable or add a slice"),
    (
        "Activar / desactivar el piloto automático",
        "Enable / disable autopilot",
    ),
    ("Activar corte", "Enable slice"),
    (
        "Activar o silenciar este corte",
        "Enable or mute this slice",
    ),
    ("activo(s)", "active"),
    ("Actualizaciones", "Updates"),
    ("Actualizando…", "Updating…"),
    ("Actualizar", "Refresh"),
    ("Actualizar índice", "Refresh index"),
    ("Ahora sonando", "Now playing"),
    ("Ajustar", "Fit"),
    ("Ajustes", "Settings"),
    ("Ajustes abiertos", "Settings opened"),
    ("Ajustes del programa", "Application settings"),
    ("Ajustes guardados", "Settings saved"),
    (
        "Ajustes y control (convertidor DXV3, MIDI, OSC, DMX, grabación)",
        "Settings and control (DXV3 converter, MIDI, OSC, DMX, recording)",
    ),
    ("Al", "To"),
    ("Al día", "Up to date"),
    ("Alcance de esta versión", "Scope of this version"),
    ("Aleatorio", "Random"),
    (
        "Alternar Composición / Preview / Salida y mapeo",
        "Switch Composition / Preview / Output and mapping",
    ),
    ("Alto", "Height"),
    ("Alto del lienzo en píxeles", "Canvas height in pixels"),
    ("Alto del recorte", "Crop height"),
    ("Alto en el lienzo", "Height on canvas"),
    ("Altura", "Height"),
    ("Altura objetivo", "Target height"),
    ("Ámbar", "Amber"),
    ("An", "Width"),
    ("Ancho", "Width"),
    ("Ancho del lienzo en píxeles", "Canvas width in pixels"),
    ("Ancho del recorte", "Crop width"),
    ("Ancho en el lienzo", "Width on canvas"),
    ("Anillos", "Rings"),
    ("Añade un corte nuevo centrado", "Add a new centered slice"),
    ("Añadí primero un universo DMX", "Add a DMX universe first"),
    ("Añadir", "Add"),
    ("Añadir a la biblioteca", "Add to library"),
    ("Añadir canal", "Add channel"),
    ("Añadir corte", "Add slice"),
    ("Añadir fixture", "Add fixture"),
    ("Añadir salida", "Add output"),
    ("Añadir universo", "Add universe"),
    ("Apagón de salida", "Output blackout"),
    (
        "Apagón de salida sin detener clips",
        "Output blackout without stopping clips",
    ),
    (
        "Apagón de salida sin detener clips (B)",
        "Output blackout without stopping clips (B)",
    ),
    ("Apagón general", "Master blackout"),
    (
        "Aplica un efecto a todo el lienzo después de los cortes.",
        "Apply an effect to the whole canvas after the slices.",
    ),
    (
        "Aplican a los fixtures seleccionados",
        "Apply to selected fixtures",
    ),
    ("Aplicar", "Apply"),
    ("Aplicar como efecto base", "Apply as base effect"),
    ("Archivo", "File"),
    ("Arcoíris", "Rainbow"),
    ("Arrancar sin precargar", "Start without preloading"),
    (
        "Arrastra un corte para moverlo · esquina inferior derecha para redimensionar",
        "Drag a slice to move it · bottom-right corner to resize",
    ),
    (
        "Arrastra un corte para moverlo; usa el tirador inferior derecho para redimensionar.",
        "Drag a slice to move it; use the bottom-right handle to resize it.",
    ),
    ("Art-Net activo", "Art-Net active"),
    (
        "Art-Net multiuniverso · 512 canales por universo",
        "Multi-universe Art-Net · 512 channels per universe",
    ),
    ("Asignar a celda activa", "Assign to active cell"),
    ("Asignar medio seleccionado", "Assign selected media"),
    ("Asociaciones MIDI borradas", "MIDI bindings cleared"),
    ("Atrás", "Back"),
    (
        "Aún no hay asociaciones aprendidas.",
        "No learned bindings yet.",
    ),
    ("Ayuda", "Help"),
    ("Ayuda rápida", "Quick help"),
    ("Azul", "Blue"),
    (
        "Baja la resolución si usas muchas capas con desenfoque.",
        "Lower the resolution if you use many layers with blur.",
    ),
    ("Biblioteca", "Library"),
    ("Blanco", "White"),
    ("Bordes", "Edges"),
    ("Borrar todas las asociaciones", "Clear all bindings"),
    ("Brillo", "Brightness"),
    ("Brillo / Contraste", "Brightness / Contrast"),
    (
        "Busca en el perfil y en todas las unidades, sin abrir carpetas.",
        "Search your profile and all drives without opening folders.",
    ),
    ("Buscando en GitHub…", "Searching GitHub…"),
    ("Buscando…", "Searching…"),
    ("Buscar", "Search"),
    ("Buscar actualizaciones", "Check for updates"),
    ("Buscar en el equipo", "Search computer"),
    ("BUSCAR EN EL EQUIPO", "SEARCH COMPUTER"),
    ("Buscar fixture integrado…", "Search built-in fixture…"),
    (
        "Buscar marca o modelo: sharpy, beam, wash, par…",
        "Search brand or model: sharpy, beam, wash, par…",
    ),
    (
        "Buscar medios o escribir una carpeta…",
        "Search media or type a folder…",
    ),
    ("Caleidoscopio", "Kaleidoscope"),
    ("Calidad", "Quality"),
    ("Cambiar de modo…", "Change mode…"),
    ("Cambiar modo", "Change mode"),
    ("Cambio por pasos", "Step change"),
    ("canales", "channels"),
    ("Cancelar", "Cancel"),
    ("Capa", "Layer"),
    ("CAPA BASE", "BASE LAYER"),
    ("Capas", "Layers"),
    ("Cargando equipo…", "Loading computer…"),
    ("Cargando estudio…", "Loading studio…"),
    ("Cargando LightShow…", "Loading LightShow…"),
    ("Cargando…", "Loading…"),
    ("CARGANDO…", "LOADING…"),
    ("Cargar", "Load"),
    ("Cargar demo", "Load demo"),
    ("Carpeta", "Folder"),
    ("Carpeta de datos", "Data folder"),
    ("Carpeta vacía", "Empty folder"),
    (
        "Carpeta vacía o sin medios reconocidos.",
        "Empty folder or no recognized media.",
    ),
    ("Carpeta…", "Folder…"),
    ("Carta de ajuste completa", "Full test card"),
    ("Catálogo", "Catalog"),
    (
        "Catálogo abierto por marca/modelo, con caché local",
        "Open brand/model catalog with local cache",
    ),
    ("Catálogo de fixtures", "Fixture catalog"),
    ("Catálogo integrado", "Built-in catalog"),
    ("Categoría", "Category"),
    ("Celda activa", "Active cell"),
    (
        "Celda no válida para soltar el medio",
        "Invalid cell to drop the media",
    ),
    ("Celda vacía", "Empty cell"),
    ("Centrar", "Center"),
    ("Centro X", "Center X"),
    ("Centro Y", "Center Y"),
    ("Cerrar", "Close"),
    ("Cerrar ventana", "Close window"),
    ("Cerrar ventana en vivo", "Close live window"),
    (
        "Cerrar ventanas y detener todas las capas",
        "Close windows and stop all layers",
    ),
    ("Círculo", "Circle"),
    ("Clásico", "Classic"),
    (
        "Clic en el thumbnail: disparar · clic en el nombre: preview · clic derecho: opciones · teclas 1–8: columna · Esc: parar todo · arrastra a otra celda para intercambiar",
        "Click thumbnail: launch · click name: preview · right-click: options · keys 1–8: column · Esc: stop all · drag to another cell to swap",
    ),
    (
        "Clic para aplicar el efecto/color base a los fixtures seleccionados.",
        "Click to apply the base effect/color to selected fixtures.",
    ),
    ("Clip de la celda seleccionada", "Clip in selected cell"),
    ("CLIP EN CELDA", "CLIP IN CELL"),
    (
        "Coloca la selección del navegador en la celda activa",
        "Place the browser selection in the active cell",
    ),
    ("Colocar en la celda activa", "Place in active cell"),
    ("Color fijo", "Solid color"),
    ("Columna", "Column"),
    ("Columna disparada", "Column launched"),
    (
        "Combiná color, movimiento de color e intensidad; guardalo como pad",
        "Combine color, color movement and intensity; save it as a pad",
    ),
    ("Compás", "Bar"),
    ("Composición", "Composition"),
    ("Comprobando caché…", "Checking cache…"),
    (
        "Consejo: añade un corte por proyector o pantalla y colócalos en el lienzo.",
        "Tip: add one slice per projector or screen and place them on the canvas.",
    ),
    (
        "Consejo: añade un corte por proyector o pantalla y colócalos en el lienzo. La vista previa usa el mismo motor de mapeo que la salida.",
        "Tip: add one slice per projector or screen and place them on the canvas. The preview uses the same mapping engine as the output.",
    ),
    ("Conservar alfa (DXT5)", "Preserve alpha (DXT5)"),
    ("Consola de luces en vivo", "Live lighting console"),
    (
        "Consola de luces en vivo · Art-Net multiuniverso",
        "Live lighting console · Multi-universe Art-Net",
    ),
    ("Constructor", "Builder"),
    ("Continuar", "Continue"),
    ("Contraste", "Contrast"),
    ("Control en directo", "Live control"),
    ("Conversión a DXV3 completada", "DXV3 conversion completed"),
    ("Conversión DXV3 completada", "DXV3 conversion completed"),
    ("Convertidor DXV3", "DXV3 converter"),
    ("Convertidor DXV3 abierto", "DXV3 converter opened"),
    ("Convertir", "Convert"),
    ("Convertir a DXV3", "Convert to DXV3"),
    ("Convertir a DXV3…", "Convert to DXV3…"),
    ("Convertir automáticamente", "Convert automatically"),
    (
        "Convertir automáticamente al importar",
        "Convert automatically on import",
    ),
    (
        "Convertir automáticamente los vídeos importados",
        "Automatically convert imported videos",
    ),
    ("Convertir clip", "Convert clip"),
    (
        "Convierte ahora a DXV3 el vídeo elegido en la biblioteca",
        "Convert the selected library video to DXV3 now",
    ),
    (
        "Convierte vídeos a DXV3 para reproducirlos en GPU sin gastar CPU.",
        "Convert videos to DXV3 to play them on GPU without spending CPU.",
    ),
    ("Convirtiendo a DXV3…", "Converting to DXV3…"),
    ("convirtiendo…", "converting…"),
    ("Convirtiendo…", "Converting…"),
    ("Copiar", "Copy"),
    ("Corte", "Slice"),
    ("Corte a pantalla completa", "Fullscreen slice"),
    ("corte(s)", "slice(s)"),
    ("Cortes (slices)", "Slices"),
    (
        "Creá movimientos y efectos simples o complejos y guardalos en el launchpad",
        "Create simple or complex movements and effects and save them to the launchpad",
    ),
    (
        "Crea un corte que ocupa todo el lienzo",
        "Create a slice covering the whole canvas",
    ),
    ("Creador", "Creator"),
    ("Creador de fixtures", "Fixture creator"),
    (
        "Crossfader A/B: las capas marcadas A o B lo siguen",
        "Crossfader A/B: layers marked A or B follow it",
    ),
    ("Ctrl+Mayús+S", "Ctrl+Shift+S"),
    ("Cuadrada", "Square"),
    ("Cuadrado", "Square"),
    ("Cuadrar 16:9", "Fit 16:9"),
    ("Cuantizar", "Quantize"),
    ("Damero", "Checker"),
    ("de", "of"),
    (
        "Definí los canales en orden DMX y guardá el perfil en tu catálogo",
        "Define the channels in DMX order and save the profile to your catalog",
    ),
    ("Degradado", "Gradient"),
    (
        "Demo lista · pulsa 1–8 para disparar columnas · espacio para el reloj",
        "Demo ready · press 1–8 to launch columns · space for the clock",
    ),
    (
        "Descargando índice de fixtures…",
        "Downloading fixture index…",
    ),
    ("Descargar v", "Download v"),
    ("Desenfoque", "Blur"),
    ("Desfase fixtures", "Fixture offset"),
    (
        "Desplazamiento horizontal (-1 a 1)",
        "Horizontal offset (-1 to 1)",
    ),
    (
        "Desplazamiento vertical (-1 a 1)",
        "Vertical offset (-1 to 1)",
    ),
    ("Desplazamiento X", "X offset"),
    ("Desplazamiento X de la esquina", "Corner X offset"),
    ("Desplazamiento Y", "Y offset"),
    ("Desplazamiento Y de la esquina", "Corner Y offset"),
    ("Desplegar barra superior", "Expand top bar"),
    ("Desplegar panel", "Expand panel"),
    ("Destino", "Destination"),
    ("Destino (píxeles)", "Destination (pixels)"),
    ("Destino IP", "Destination IP"),
    ("Detalles…", "Details…"),
    ("Detener", "Stop"),
    ("Detener esta capa", "Stop this layer"),
    ("Detener grabación", "Stop recording"),
    ("Detener OSC", "Stop OSC"),
    ("Detener reloj", "Stop clock"),
    ("Detener todas las capas", "Stop all layers"),
    (
        "Detener todos los vídeos y clips",
        "Stop all videos and clips",
    ),
    ("Detiene todas las capas (Esc)", "Stops all layers (Esc)"),
    ("Diferencia", "Difference"),
    ("Dirección", "Address"),
    ("Disparar clip", "Launch clip"),
    ("Disparar la columna completa", "Launch full column"),
    ("disparo en cola", "queued launch"),
    (
        "Disparo en cola: entra en el siguiente tiempo fuerte",
        "Queued launch: enters on the next downbeat",
    ),
    ("DMX desactivado", "DMX disabled"),
    (
        "Doble clic para colocar en la celda activa · o arrastra a una celda.",
        "Double-click to place in the active cell · or drag to a cell.",
    ),
    (
        "Dos ranuras por capa. El LFO puede modular el parámetro principal de cada ranura.",
        "Two slots per layer. The LFO can modulate the main parameter of each slot.",
    ),
    ("Duplicar", "Duplicate"),
    ("Duplicar corte", "Duplicate slice"),
    ("Duración", "Duration"),
    ("DXV3 en caché reutilizado", "Cached DXV3 reused"),
    ("Efecto", "Effect"),
    ("Efecto 1", "Effect 1"),
    ("Efecto 2", "Effect 2"),
    (
        "Efecto aplicado a los fixtures seleccionados",
        "Effect applied to selected fixtures",
    ),
    ("Efecto de salida", "Output effect"),
    (
        "Efecto eliminado del launchpad",
        "Effect removed from launchpad",
    ),
    ("Efectos", "Effects"),
    ("Efectos por capa", "Layer effects"),
    ("Efectos y colores", "Effects and colors"),
    ("Ej: Cuadrado lento", "E.g.: Slow square"),
    ("Ej: Strobe rojo", "E.g.: Red strobe"),
    (
        "El fixture necesita al menos un canal",
        "The fixture needs at least one channel",
    ),
    (
        "El medio seleccionado no es un vídeo",
        "The selected media is not a video",
    ),
    (
        "Elegí el modo de esta sesión. Podés cambiar cuando quieras.",
        "Choose the mode for this session. You can change it anytime.",
    ),
    (
        "Elegí una forma, su tamaño, velocidad y desfase entre fixtures",
        "Choose a shape, its size, speed and offset between fixtures",
    ),
    ("Elegir vídeo", "Choose video"),
    ("Elegir vídeo…", "Choose video…"),
    ("elementos", "items"),
    (
        "Elige antes un medio o un generador en el navegador",
        "Choose a media item or generator in the browser first",
    ),
    (
        "Elige un medio o una celda de la matriz",
        "Choose a media item or a matrix cell",
    ),
    ("Elige un vídeo para convertir", "Choose a video to convert"),
    ("Eliminar", "Delete"),
    ("Eliminar corte", "Delete slice"),
    ("Eliminar del launchpad", "Remove from launchpad"),
    ("Eliminar fixture", "Delete fixture"),
    ("Eliminar la salida seleccionada", "Delete selected output"),
    ("Elipse", "Ellipse"),
    (
        "Empezar / terminar la grabación a MP4",
        "Start / stop MP4 recording",
    ),
    ("En caché", "Cached"),
    ("En espera", "Standby"),
    ("En marcha", "Running"),
    ("En vivo", "Live"),
    ("EN VIVO", "LIVE"),
    ("Enfoque", "Focus"),
    (
        "Enter abre o importa · Ctrl+Enter coloca en la celda activa · arrastra a una celda · Esc cierra",
        "Enter opens or imports · Ctrl+Enter places in active cell · drag to a cell · Esc closes",
    ),
    ("Entrada", "Ease in"),
    ("Enviar", "Send"),
    ("Equipo", "Computer"),
    ("Error al convertir: ", "Conversion error: "),
    ("Error de envío", "Send error"),
    ("Esc (ventana de salida)", "Esc (output window)"),
    ("Escala", "Scale"),
    ("Escala del contenido", "Content scale"),
    (
        "Escribí un nombre de modelo para el fixture",
        "Enter a model name for the fixture",
    ),
    ("Escuchar solo esta capa", "Solo this layer"),
    ("Ese vídeo ya está en DXV3", "That video is already DXV3"),
    ("Espectro", "Spectrum"),
    ("Espejar fixtures alternos", "Mirror alternate fixtures"),
    ("Espejo", "Mirror"),
    ("Espiral", "Spiral"),
    ("esta carpeta", "this folder"),
    ("Esta carpeta", "This folder"),
    ("Estado", "Status"),
    ("Estado del motor", "Engine status"),
    ("Estrellas", "Starfield"),
    ("Estudio", "Studio"),
    ("Exclusión", "Exclusion"),
    ("Exportar", "Export"),
    ("F (ventana de salida)", "F (output window)"),
    (
        "F: pantalla completa · Esc: salir",
        "F: fullscreen · Esc: exit",
    ),
    ("Fabricante", "Manufacturer"),
    ("Fecha", "Date"),
    ("ffmpeg listo", "ffmpeg ready"),
    ("ffmpeg no encontrado", "ffmpeg not found"),
    (
        "ffmpeg no encontrado para la miniatura de vídeo",
        "ffmpeg not found for video thumbnail",
    ),
    ("Fijo", "Fixed"),
    ("Filtrar biblioteca…", "Filter library…"),
    ("Filtrar carpeta…", "Filter folder…"),
    ("Filtro", "Filter"),
    (
        "Fixture importado al catálogo local",
        "Fixture imported into the local catalog",
    ),
    (
        "fixture(s) · perfil, modo, universo y dirección DMX",
        "fixture(s) · profile, mode, universe and DMX address",
    ),
    ("fixture(s) reciben los pads", "fixture(s) receive the pads"),
    ("Fixtures seleccionados", "Selected fixtures"),
    ("Fixtures y universos", "Fixtures and universes"),
    ("Flujo de trabajo", "Workspace"),
    ("Forma", "Shape"),
    ("Formato", "Format"),
    ("Fotogramas", "Frames"),
    ("Fotogramas objetivo", "Target frames"),
    ("Franjas", "Stripes"),
    ("Generador", "Generator"),
    ("Generando miniaturas", "Generating thumbnails"),
    ("Generando miniaturas…", "Generating thumbnails…"),
    ("Genérico", "Generic"),
    ("GIF animado", "Animated GIF"),
    (
        "Graba la primera salida (o la composición) a MP4 con ffmpeg",
        "Record the first output (or the composition) to MP4 with ffmpeg",
    ),
    ("Grabación", "Recording"),
    (
        "grabación: no se pudo cerrar el archivo",
        "recording: could not close the file",
    ),
    ("Grabar", "Record"),
    ("Grabar salida", "Record output"),
    ("Grupo", "Group"),
    (
        "Guarda o abre un proyecto para editar sus salidas.",
        "Save or open a project to edit its outputs.",
    ),
    ("Guardar", "Save"),
    ("Guardar ahora", "Save now"),
    ("Guardar ajustes", "Save settings"),
    ("Guardar como…", "Save as…"),
    ("Guardar en launchpad", "Save to launchpad"),
    ("Guardar perfil", "Save profile"),
    ("Guardar proyecto", "Save project"),
    ("H o F1", "H or F1"),
    ("Hay", "There is"),
    (
        "Hay una actualización de OSVJ publicada en GitHub: pasás de la v",
        "An OSVJ update has been published on GitHub: you are on v",
    ),
    (
        "Haz clic en una columna para lanzar; doble clic en una celda para lanzar ese clip",
        "Click a column to launch; double-click a cell to launch that clip",
    ),
    ("Imagen", "Image"),
    ("Imágenes", "Images"),
    ("Importar", "Import"),
    ("Importar y añadir", "Import and add"),
    ("Índice online no cargado", "Online index not loaded"),
    ("Inf. der.", "Bottom right"),
    ("Inf. izq.", "Bottom left"),
    ("Infinito (figura 8)", "Infinity (figure 8)"),
    ("Iniciando…", "Starting…"),
    ("Iniciar OSC", "Start OSC"),
    ("Intensidad", "Intensity"),
    ("Interfaz Tauri + Svelte", "Tauri + Svelte interface"),
    ("Invertir", "Invert"),
    ("Invertir sentido", "Reverse direction"),
    ("IP o IP:puerto", "IP or IP:port"),
    (
        "La biblioteca está vacía.\nImporta imágenes, GIF, vídeo o audio, usa un generador o busca en el equipo.",
        "The library is empty.\nImport images, GIF, video or audio, use a generator or search your computer.",
    ),
    (
        "La biblioteca y las miniaturas se cargan en segundo plano mientras el estudio permanece cerrado.",
        "The library and thumbnails load in the background while the studio stays closed.",
    ),
    (
        "La carta muestra hora, pantalla y tamaño del corte seleccionado; se actualiza al mover o redimensionar.",
        "The test card shows the time, screen and size of the selected slice; it updates when moved or resized.",
    ),
    ("La columna ", "Column "),
    (
        "La conversión se pausa durante la reproducción o grabación. 0 conserva el tamaño original.",
        "Conversion pauses during playback or recording. 0 keeps the original size.",
    ),
    (
        "La conversión sigue en segundo plano si sigues trabajando; el progreso queda en la barra inferior.",
        "Conversion continues in the background if you keep working; progress stays in the bottom bar.",
    ),
    (
        "La ventana de salida se puede poner a pantalla completa o mover a otro monitor.",
        "The output window can go fullscreen or move to another monitor.",
    ),
    ("Lado a lado (espejado)", "Side by side (mirrored)"),
    (
        "Lanza una columna o un clip para empezar",
        "Launch a column or a clip to get started",
    ),
    (
        "Lanza una columna o un clip para verlo aquí y en el monitor EN VIVO.",
        "Launch a column or a clip to see it here and on the LIVE monitor.",
    ),
    ("Lanzador de clips", "Clip launcher"),
    ("Lanzar clip en esta capa", "Launch clip on this layer"),
    (
        "Las versiones nuevas se detectan en github.com/byKarpe/OSVJ usando etiquetas vX.Y.Z y te avisan al arrancar.",
        "New versions are detected at github.com/byKarpe/OSVJ using vX.Y.Z tags and notify you on startup.",
    ),
    ("Leyendo biblioteca", "Reading library"),
    ("Leyendo carpeta…", "Reading folder…"),
    ("LFO sincronizado", "LFO synchronized"),
    ("Libre", "Free"),
    ("Lienzo de salida", "Output canvas"),
    ("Lineal", "Linear"),
    ("Listo", "Ready"),
    ("Listo · ", "Ready · "),
    ("Llenar", "Fill"),
    ("Llenar lienzo", "Fill canvas"),
    (
        "Los cortes desactivados no se dibujan en la salida.",
        "Disabled slices are not drawn on the output.",
    ),
    ("Luz dura", "Hard light"),
    ("Luz suave", "Soft light"),
    ("Maestro", "Master"),
    ("Mantener presionado para superponer", "Hold to overlay"),
    ("Mapeo", "Mapping"),
    ("Mapeo de salida", "Output mapping"),
    ("Mapeo de salida abierto", "Output mapping opened"),
    ("Mapeo de salida…", "Output mapping…"),
    ("Marca el tempo con clics", "Tap the tempo"),
    ("Más tarde", "Later"),
    ("más…", "more…"),
    ("Máscara", "Mask"),
    ("Matiz", "Hue"),
    ("Maximizar", "Maximize"),
    (
        "Medio añadido. Selecciona una celda de la rejilla para usarlo.",
        "Media added. Select a grid cell to use it.",
    ),
    ("Medios", "Media"),
    (
        "Medios (imagen, GIF, vídeo, audio)",
        "Media (image, GIF, video, audio)",
    ),
    ("Menú", "Menu"),
    (
        "Mezcla activa: mantené presionado un pad para superponerlo; al soltar vuelve el efecto base.",
        "Active blend: hold a pad to overlay it; release to return to the base effect.",
    ),
    ("MEZCLA TEMPORAL ACTIVA", "TEMPORARY BLEND ACTIVE"),
    ("Mezclador", "Mixer"),
    ("Mezclar efectos", "Blend effects"),
    ("Mi Moving Head", "My Moving Head"),
    ("MIDI desconectado", "MIDI disconnected"),
    ("MIDI learn cancelado", "MIDI learn cancelled"),
    ("miniatura cancelada", "thumbnail cancelled"),
    ("Minimizar", "Minimize"),
    ("Mixto", "Mixed"),
    ("Modelo", "Model"),
    ("Modo", "Mode"),
    ("Modo 1", "Mode 1"),
    ("Modo de color", "Color mode"),
    ("Modo Estudio", "Studio mode"),
    ("Modo LightShow", "LightShow mode"),
    ("Modo LightShow · DMX", "LightShow mode · DMX"),
    ("Monitor en vivo", "Live monitor"),
    ("Monitores", "Monitors"),
    (
        "Mosaico original con todos los bloques abiertos",
        "Original mosaic with all blocks open",
    ),
    ("Mostrar monitores", "Show monitors"),
    ("Mostrar u ocultar capa", "Show or hide layer"),
    ("Mostrar u ocultar la capa", "Show or hide layer"),
    ("Motor", "Engine"),
    ("Movimiento", "Movement"),
    (
        "Movimiento aplicado a los fixtures seleccionados",
        "Movement applied to selected fixtures",
    ),
    (
        "Movimiento eliminado del launchpad",
        "Movement removed from launchpad",
    ),
    ("Movimientos", "Movements"),
    ("Multiplicar", "Multiply"),
    ("Música", "Music"),
    ("Nada lanzado todavía", "Nothing playing yet"),
    ("Navegador", "Browser"),
    ("Negro", "Blackout"),
    ("NEGRO", "BLACK"),
    (
        "Ningún medio coincide con el filtro.",
        "No media matches the filter.",
    ),
    ("Ninguna celda", "No cell"),
    ("Ninguno", "None"),
    (
        "No avisar de esta versión",
        "Don't notify about this version",
    ),
    ("no encontrado", "not found"),
    ("No encontrado", "Not found"),
    (
        "no encontrado (instala ffmpeg o define OSVJ_FFMPEG)",
        "not found (install ffmpeg or set OSVJ_FFMPEG)",
    ),
    (
        "No hay cortes. Añade uno para empezar a mapear.",
        "No slices. Add one to start mapping.",
    ),
    (
        "No hay direcciones libres en el universo para ese fixture",
        "No free addresses in the universe for that fixture",
    ),
    ("No hay perfiles disponibles", "No profiles available"),
    ("No hay proyecto cargado", "No project loaded"),
    ("No hay puertos MIDI disponibles", "No MIDI ports available"),
    ("No se pudo abrir", "Could not open"),
    ("no se pudo cargar", "could not load"),
    ("No se pudo cargar", "Could not load"),
    ("No se pudo comprobar", "Could not check"),
    ("No se pudo guardar", "Could not save"),
    (
        "No se pudo iniciar la interfaz",
        "Could not start the interface",
    ),
    ("No se pudo iniciar LightShow", "Could not start LightShow"),
    ("No volver a preguntar", "Don't ask again"),
    ("Nombre", "Name"),
    ("Nombre del archivo, p. ej. boda", "File name, e.g. wedding"),
    ("Nombre del proyecto", "Project name"),
    ("Nueva demo", "New demo"),
    ("Nueva demo cargada", "New demo loaded"),
    ("Nueva salida", "New output"),
    ("Nueva versión", "New version"),
    ("Nueva versión disponible", "New version available"),
    ("Nuevo", "New"),
    ("Nuevo efecto", "New effect"),
    ("Nuevo movimiento", "New movement"),
    ("o al", "or to"),
    ("Objetivo", "Target"),
    ("Ondas", "Waves"),
    ("Opacidad", "Opacity"),
    ("Opacidad capa 1", "Layer 1 opacity"),
    ("Opacidad capa 2", "Layer 2 opacity"),
    ("Opacidad capa 3", "Layer 3 opacity"),
    ("Opacidad capa 4", "Layer 4 opacity"),
    (
        "Opacidad maestra de toda la composición",
        "Master opacity of the whole composition",
    ),
    (
        "OpenSource VJ · mezclador de vídeo en directo",
        "OpenSource VJ · live video mixer",
    ),
    ("Optimizar el seleccionado", "Optimize selected"),
    ("Origen", "Origin"),
    ("Origen (0–1)", "Origin (0–1)"),
    ("OSC detenido", "OSC stopped"),
    ("Oscurecer", "Darken"),
    ("Óvalo", "Oval"),
    ("Pan fino", "Fine pan"),
    ("Pantalla", "Screen"),
    ("Pantalla completa", "Fullscreen"),
    (
        "Pantalla completa · F11 o Esc para salir",
        "Fullscreen · F11 or Esc to exit",
    ),
    ("Pantalla completa (F11)", "Fullscreen (F11)"),
    ("Pantalla completa de la salida", "Output fullscreen"),
    (
        "Pantalla completa de la ventana principal",
        "Main window fullscreen",
    ),
    ("paq.", "pkg."),
    ("paquete(s)", "package(s)"),
    ("para añadir uno.", "to add one."),
    ("Parar", "Stop"),
    ("Parar todo", "Stop all"),
    ("Parcheo de fixtures", "Fixture patching"),
    ("Parpadeo", "Blink"),
    ("Patrón de prueba", "Test pattern"),
    ("Pausa", "Pause"),
    ("Pegar", "Paste"),
    ("Perfil", "Profile"),
    ("Perfil creado: ", "Profile created: "),
    (
        "Perfiles de Open Fixture Library (MIT). Se importan a tu catálogo local; no se copian perfiles de software comercial.",
        "Open Fixture Library profiles (MIT). They are imported into your local catalog; profiles from commercial software are not copied.",
    ),
    (
        "Perfiles genéricos listos para parchear",
        "Generic profiles ready to patch",
    ),
    ("Personalizado", "Custom"),
    ("Perspectiva (esquinas)", "Perspective (corners)"),
    ("Pestañas", "Tabs"),
    ("Piloto", "Pilot"),
    ("Piloto automático activado", "Autopilot enabled"),
    ("Piloto automático de columnas (A)", "Column autopilot (A)"),
    ("Piloto automático desactivado", "Autopilot disabled"),
    ("Pixelado", "Pixelate"),
    ("Plegar barra superior", "Collapse top bar"),
    ("Plegar panel", "Collapse panel"),
    ("Plugin externo", "External plugin"),
    ("Poné un nombre al efecto", "Enter a name for the effect"),
    (
        "Poné un nombre al movimiento",
        "Enter a name for the movement",
    ),
    ("Posición", "Position"),
    ("Posición X en el lienzo", "X position on canvas"),
    ("Posición Y en el lienzo", "Y position on canvas"),
    ("Posterizar", "Posterize"),
    ("Preparando motor y shaders", "Preparing engine and shaders"),
    ("Preparando salida…", "Preparing output…"),
    ("Preview / En vivo", "Preview / Live"),
    ("Previsualización", "Preview"),
    ("Profundidad", "Depth"),
    (
        "Proyecta esta salida a pantalla completa (Esc para salir)",
        "Project this output fullscreen (Esc to exit)",
    ),
    (
        "Proyecta la ventana principal completa",
        "Project the whole main window",
    ),
    ("Proyecto", "Project"),
    ("Proyecto antiguo (Umbral)", "Old project (Threshold)"),
    ("Proyecto cargado", "Project loaded"),
    ("Proyecto guardado", "Project saved"),
    ("Proyecto OSVJ", "OSVJ project"),
    ("Proyecto vacío", "Empty project"),
    (
        "Proyecto vacío · importa medios con el navegador",
        "Empty project · import media with the browser",
    ),
    ("Publicada", "Published"),
    ("Puerto", "Port"),
    (
        "Pulsa una celda de la rejilla o las teclas 1–8",
        "Press a grid cell or keys 1–8",
    ),
    ("Pulso", "Pulse"),
    ("Quitar", "Remove"),
    ("Quitar clip", "Remove clip"),
    ("Quitar color", "Remove color"),
    ("Re-lanzar", "Relaunch"),
    ("Recargar", "Reload"),
    ("Recientes", "Recent"),
    (
        "Recoloca los bloques sin reabrir los cerrados",
        "Rearrange blocks without reopening closed ones",
    ),
    ("Recorte", "Crop"),
    ("Recorte horizontal de origen", "Source horizontal crop"),
    ("Recorte vertical de origen", "Source vertical crop"),
    ("Rectángulo", "Rectangle"),
    ("Recursos", "Resources"),
    ("Redimensionar", "Resize"),
    (
        "Redondea las esquinas del corte (0 = esquinas rectas)",
        "Round slice corners (0 = square corners)",
    ),
    ("Redondeo", "Rounding"),
    ("Reiniciar", "Restart"),
    ("Reiniciar esquinas", "Reset corners"),
    ("Reintentar fallidos", "Retry failed"),
    ("Rejilla", "Grid"),
    ("Reloj", "Clock"),
    ("Reloj detenido en el compás 1", "Clock stopped on bar 1"),
    ("Reloj en marcha", "Clock running"),
    ("Reloj en pausa", "Clock paused"),
    ("Renderizando vista previa…", "Rendering preview…"),
    ("Rendimiento", "Performance"),
    (
        "Rendimiento, conversión y rutas del programa.",
        "Performance, conversion and application paths.",
    ),
    ("Renombrar", "Rename"),
    ("Repetir al acabar", "Repeat when finished"),
    ("Reproducir", "Play"),
    (
        "Reproducir / pausar el reloj musical",
        "Play / pause musical clock",
    ),
    ("Resolución", "Resolution"),
    ("Resolución de trabajo", "Working resolution"),
    (
        "Resolución, FPS, control y rutas",
        "Resolution, FPS, control and paths",
    ),
    ("Respiración", "Breathe"),
    (
        "Resultados del buscador en la sección de arriba.",
        "Search results in the section above.",
    ),
    ("Rojo", "Red"),
    ("Rombo", "Diamond"),
    ("Rotación", "Rotation"),
    ("Rotación en grados", "Rotation in degrees"),
    ("Rueda de color", "Color wheel"),
    ("Ruta", "Path"),
    ("Rutas", "Paths"),
    ("Rutas y diagnóstico", "Paths and diagnostics"),
    ("Salida", "Ease out"),
    ("Salida / Mapeo", "Output / Mapping"),
    ("Salida 1", "Output 1"),
    ("Salida Art-Net", "Art-Net output"),
    ("Salida Art-Net desactivada", "Art-Net output disabled"),
    ("Salida eliminada", "Output deleted"),
    ("Salida en negro", "Output blackout"),
    (
        "Salida en negro (B para volver)",
        "Output blackout (B to return)",
    ),
    ("Salida en ventana normal", "Output in normal window"),
    ("Salida externa", "External output"),
    ("Salida restaurada", "Output restored"),
    (
        "Salidas, cortes (slices), perspectiva y formas. Arrastra los cortes sobre el lienzo.",
        "Outputs, slices, perspective and shapes. Drag slices on the canvas.",
    ),
    ("Salir", "Exit"),
    ("Salir de pantalla completa", "Exit fullscreen"),
    ("Saturación", "Saturation"),
    (
        "Se abrirá la página de descarga de GitHub en tu navegador.",
        "The GitHub download page will open in your browser.",
    ),
    (
        "Se aplica a todo el lienzo después de componer los cortes",
        "Applied to the whole canvas after composing slices",
    ),
    (
        "Se reintentará la optimización de los vídeos que fallaron",
        "Optimization of failed videos will be retried",
    ),
    ("Secuencia", "Sequence"),
    ("Secuencial", "Sequential"),
    ("Seguir trabajando", "Keep working"),
    (
        "Segundos de fundido al entrar un clip nuevo (0 = corte seco)",
        "Fade seconds when a new clip enters (0 = hard cut)",
    ),
    ("Selección", "Selection"),
    (
        "Selecciona un medio en la biblioteca para asignarlo, o una celda de la matriz para lanzar su clip.",
        "Select a media item in the library to assign it, or a matrix cell to launch its clip.",
    ),
    (
        "Selecciona un vídeo de la biblioteca para optimizarlo",
        "Select a library video to optimize it",
    ),
    (
        "Seleccionar capa para transformar y aplicar efectos",
        "Select layer to transform and apply effects",
    ),
    ("Seleccionar todo", "Select all"),
    ("Seno", "Sine"),
    ("Separación RGB", "RGB split"),
    (
        "Sesión anterior recuperada (autosave)",
        "Previous session recovered (autosave)",
    ),
    ("Shaders compilados", "Shaders compiled"),
    ("Shaders en caché", "Shaders cached"),
    ("Sí", "Yes"),
    ("Sierra", "Saw"),
    (
        "Sin conexión con el catálogo online (",
        "No connection to the online catalog (",
    ),
    ("Sin corte", "No slice"),
    ("sin ffmpeg", "no ffmpeg"),
    (
        "Sin fixtures. Añadí uno y elegí perfil, modo, universo y dirección.",
        "No fixtures. Add one and choose profile, mode, universe and address.",
    ),
    ("Sin grupo", "Ungrouped"),
    ("SIN GUARDAR", "UNSAVED"),
    ("Sin LFO", "No LFO"),
    ("Sin máscara", "No mask"),
    ("Sin MIDI", "No MIDI"),
    ("Sin miniaturas pendientes", "No pending thumbnails"),
    ("Sin resultados", "No results"),
    ("Sin resultados para «", "No results for «"),
    ("Sin selección", "No selection"),
    ("SIN SEÑAL", "NO SIGNAL"),
    ("Sin señal en directo", "No live signal"),
    ("Sin título", "Untitled"),
    ("Sin vista previa", "No preview"),
    ("Sobreexponer", "Color dodge"),
    ("Suave", "Smooth"),
    ("Suavizado", "Softness"),
    ("Subexponer", "Color burn"),
    ("Subir", "Up"),
    ("Subir a la carpeta padre", "Up to parent folder"),
    ("Sumar", "Add"),
    ("Sup. der.", "Top right"),
    ("Sup. izq.", "Top left"),
    ("Superponer", "Overlay"),
    (
        "Superposición temporal de efectos y colores",
        "Temporary overlay of effects and colors",
    ),
    ("Tamaño", "Size"),
    ("Tempo del reloj musical", "Musical clock tempo"),
    ("Tiempo", "Time"),
    ("Tilt fino", "Fine tilt"),
    ("Tinte", "Tint"),
    ("Tipo", "Type"),
    ("Todas las capas detenidas", "All layers stopped"),
    (
        "Todavía no creaste efectos propios. Los que guardes aparecen acá y en el launchpad de Pads.",
        "You haven't created custom effects yet. Saved ones appear here and on the Pads launchpad.",
    ),
    (
        "Todavía no creaste movimientos propios. Los que guardes aparecen acá y en el launchpad de Pads.",
        "You haven't created custom movements yet. Saved ones appear here and on the Pads launchpad.",
    ),
    (
        "Todavía no hay fixtures parcheados. Andá a",
        "No fixtures patched yet. Go to",
    ),
    ("todo el equipo", "whole computer"),
    ("Todo el equipo", "Whole computer"),
    ("Todo en caché", "Everything cached"),
    ("Todos", "All"),
    (
        "Todos los cortes están desactivados",
        "All slices are disabled",
    ),
    ("Todos los proyectos", "All projects"),
    ("Tono", "Hue"),
    ("Trama", "Screen"),
    ("Transformación", "Transform"),
    (
        "Transformación, transición, LFO, efectos y máscara",
        "Transform, transition, LFO, effects and mask",
    ),
    ("Transición", "Transition"),
    ("Transición de clip", "Clip transition"),
    ("Transición suave", "Smooth transition"),
    ("Triángulo", "Triangle"),
    ("Ultravioleta", "Ultraviolet"),
    (
        "Un clic selecciona · doble clic abre carpetas o importa medios · arrastra a una celda para colocarlo.",
        "One click selects · double-click opens folders or imports media · drag to a cell to place it.",
    ),
    ("Unidades", "Drives"),
    ("Universo", "Universe"),
    ("Universo Art-Net", "Art-Net universe"),
    ("Universos DMX", "DMX universes"),
    (
        "Universos DMX, parcheo de fixtures, pads de movimiento, colores/efectos, mezcla temporal y Art-Net.",
        "DMX universes, fixture patching, movement pads, colors/effects, temporary blending and Art-Net.",
    ),
    ("Usar aquí", "Use here"),
    ("Usar en la celda seleccionada", "Use in selected cell"),
    ("Usar sin convertir", "Use without converting"),
    ("Usuario", "User"),
    ("Vaciar recientes", "Clear recent"),
    ("Velocidad", "Speed"),
    ("Velocidad efecto", "Effect speed"),
    (
        "Ventana de salida abierta · arrastra cortes en la pestaña Salida",
        "Output window open · drag slices in the Output tab",
    ),
    (
        "Ventana de salida abierta · F para pantalla completa · Esc para salir",
        "Output window open · F for fullscreen · Esc to exit",
    ),
    ("Ventana normal", "Normal window"),
    (
        "Ver progreso de conversión DXV3",
        "View DXV3 conversion progress",
    ),
    ("Verde", "Green"),
    ("Versión", "Version"),
    ("Versión actual", "Current version"),
    ("Versión instalada", "Installed version"),
    ("vídeo", "video"),
    ("Vídeo", "Video"),
    (
        "Video en vivo, mapeo de pantallas, carta de ajuste, lanzador de clips, DXV3 y convertidor.",
        "Live video, screen mapping, test card, clip launcher, DXV3 and converter.",
    ),
    ("vídeo listo", "video ready"),
    ("Vídeo y formatos", "Video and formats"),
    (
        "vídeo(s) que no están en formato apto para GPU. Convertirlos a DXV3 libera CPU y\n          evita tirones durante el directo.",
        "video(s) not in a GPU-ready format. Converting them to DXV3 frees CPU and avoids stutters during live shows.",
    ),
    ("Vídeos", "Videos"),
    ("Vista en vivo — OSVJ", "Live view — OSVJ"),
    ("Vista previa", "Preview"),
    ("Vista previa de la salida", "Output preview"),
    (
        "visual procedural · sin ficheros",
        "procedural visual · no files",
    ),
    ("Volumen", "Volume"),
    ("Volver a", "Back to"),
    (
        "Vuelve a mostrar la composición y el preview",
        "Show composition and preview again",
    ),
    ("Ya está en DXV3", "Already DXV3"),
];

/// Plantillas formateadas ES→EN (los `{...}` se conservan en el mismo orden).
const TEMPLATES: &[(&str, &str)] = &[
    (
        "«{}» optimizado a DXV3 · {text}",
        "«{}» optimized to DXV3 · {text}",
    ),
    (
        "«{name}» añadido a la biblioteca",
        "«{name}» added to library",
    ),
    (
        "«{name}» en capa {} · columna {}",
        "«{name}» in layer {} · column {}",
    ),
    (
        "«{name}» ya estaba en la biblioteca",
        "«{name}» was already in the library",
    ),
    ("{:.0} UI · {:.0} vídeo", "{:.0} UI · {:.0} video"),
    (
        "{} · {}×{} · {} medios · {} clips · {} activa(s) · {} audio",
        "{} · {}×{} · {} media · {} clips · {} active · {} audio",
    ),
    ("{} capas · {} columnas", "{} layers · {} columns"),
    ("{} conversión(es) en cola", "{} conversion(s) queued"),
    ("{} corte(s) · {}×{} px", "{} slice(s) · {}×{} px"),
    ("{} descartes", "{} dropped"),
    ("{} medio(s)", "{} media item(s)"),
    (
        "{} medios cargados · {:.1} MB · {} capa(s) activa(s)",
        "{} media loaded · {:.1} MB · {} active layer(s)",
    ),
    (
        "{} vídeo(s) no se pudieron convertir. Revisa el log y reintenta.",
        "{} video(s) could not be converted. Check the log and try again.",
    ),
    (
        "{active_count} capa(s) activa(s)",
        "{active_count} active layer(s)",
    ),
    (
        "{active} activa(s) · {pending} en cola",
        "{active} active · {pending} queued",
    ),
    (
        "{APP_SHORT} · v{APP_VERSION}",
        "{APP_SHORT} · v{APP_VERSION}",
    ),
    ("{beats:.0} beats", "{beats:.0} beats"),
    (
        "{count} medios importados · elige una celda o arrastra a la rejilla",
        "{count} media imported · choose a cell or drag to the grid",
    ),
    ("{count} resultado(s)", "{count} result(s)"),
    ("{count} visuales", "{count} visuals"),
    (
        "{text} · añadido a la biblioteca",
        "{text} · added to library",
    ),
    ("■ Detener {:02}:{:02}", "■ Stop {:02}:{:02}"),
    ("Aprender {}", "Learn {}"),
    (
        "Art-Net activo · {} paquete(s) · universo {}",
        "Art-Net active · {} packet(s) · universe {}",
    ),
    (
        "Asociación CC{controller} eliminada",
        "CC{controller} binding deleted",
    ),
    (
        "Buscando… {count} encontrado(s)",
        "Searching… {count} found",
    ),
    ("Capa {} · Col {}", "Layer {} · Col {}"),
    ("Capa {} · detalles", "Layer {} · details"),
    ("Capa {} detenida", "Layer {} stopped"),
    ("Carpeta: {}", "Folder: {}"),
    (
        "Celda vacía: capa {} · columna {}",
        "Empty cell: layer {} · column {}",
    ),
    (
        "Clip intercambiado: capa {} · columna {} con capa {} · columna {}",
        "Clip swapped: layer {} · column {} with layer {} · column {}",
    ),
    ("Clip: {clip_name}", "Clip: {clip_name}"),
    ("Columna {} disparada", "Column {} launched"),
    ("Compás {bar} · {within:.2}", "Bar {bar} · {within:.2}"),
    ("Conversión DXV3: {err}", "DXV3 conversion: {err}"),
    (
        "Convirtiendo «{name}» a DXV3…",
        "Converting «{name}» to DXV3…",
    ),
    ("Convirtiendo a DXV3: {}", "Converting to DXV3: {}"),
    (
        "Convirtiendo… {frames} fotogramas · {:.0} s",
        "Converting… {frames} frames · {:.0} s",
    ),
    ("CORTE {} DE {}", "SLICE {} OF {}"),
    ("Corte {number}", "Slice {number}"),
    ("CPU {:.0}%", "CPU {:.0}%"),
    ("Destino: {}", "Destination: {}"),
    ("Detalles · Capa {}", "Details · Layer {}"),
    (
        "Disparar la columna {} completa (tecla {})",
        "Launch full column {} (key {})",
    ),
    (
        "DMX Art-Net a {} · universo {}",
        "DMX Art-Net to {} · universe {}",
    ),
    (
        "DXV3 listo: {} · {}×{} · {} fotogramas · {:.1} MB",
        "DXV3 ready: {} · {}×{} · {} frames · {:.1} MB",
    ),
    ("DXV3: {err}", "DXV3: {err}"),
    ("Error al disparar: {err}", "Launch error: {err}"),
    (
        "espacio insuficiente en disco ({:.1} GB libres); DXV3 ocupa bastante más que el original",
        "not enough disk space ({:.1} GB free); DXV3 takes much more space than the original",
    ),
    ("Espacio: {}", "Workspace: {}"),
    ("Esperando CC para «{}»…", "Waiting for CC for «{}»…"),
    ("Formato no reconocido: {}", "Unrecognized format: {}"),
    ("GPU · {}", "GPU · {}"),
    ("Grabación guardada: {}", "Recording saved: {}"),
    (
        "Grabando {:.0} fps · {} frames · {:.1} s",
        "Recording {:.0} fps · {} frames · {:.1} s",
    ),
    (
        "Grabando {width}×{height} a {} fps · {}",
        "Recording {width}×{height} at {} fps · {}",
    ),
    ("Guardado: {}", "Saved: {}"),
    (
        "MIDI aprendido: CC{controller} → {}",
        "MIDI learned: CC{controller} → {}",
    ),
    ("MIDI conectado: {name}", "MIDI connected: {name}"),
    (
        "MIDI learn: mueve un control para asignarlo a {}",
        "MIDI learn: move a control to assign it to {}",
    ),
    (
        "Mostrando las primeras {} entradas.",
        "Showing the first {} entries.",
    ),
    (
        "no es un medio reconocido: {}",
        "not a recognized media file: {}",
    ),
    ("no es una carpeta: {}", "not a folder: {}"),
    ("no se pudo abrir {}: {err}", "could not open {}: {err}"),
    (
        "No se pudo abrir el proyecto: {err}",
        "Could not open project: {err}",
    ),
    (
        "No se pudo cargar «{name}»: {err}",
        "Could not load «{name}»: {err}",
    ),
    (
        "No se pudo convertir a DXV3: {err}",
        "Could not convert to DXV3: {err}",
    ),
    (
        "no se pudo crear el hilo de conversión: {err}",
        "could not create conversion thread: {err}",
    ),
    (
        "no se pudo crear el hilo de escaneo: {err}",
        "could not create scan thread: {err}",
    ),
    ("No se pudo guardar: {err}", "Could not save: {err}"),
    (
        "No se pudo optimizar a DXV3: {err}",
        "Could not optimize to DXV3: {err}",
    ),
    ("No se pudo reproducir: {err}", "Could not play: {err}"),
    (
        "Optimizando «{}» a DXV3 en segundo plano…",
        "Optimizing «{}» to DXV3 in the background…",
    ),
    ("OSC escuchando en UDP {}", "OSC listening on UDP {}"),
    ("Pantalla {}", "Screen {}"),
    ("Pantalla {} (completa)", "Screen {} (full)"),
    ("Pantalla {number}", "Screen {number}"),
    ("Piloto automático · columna {}", "Autopilot · column {}"),
    ("Piloto automático: {err}", "Autopilot: {err}"),
    ("Proyecto cargado: {}", "Project loaded: {}"),
    ("Proyecto cargado: {name}", "Project loaded: {name}"),
    ("RAM {:.0}%", "RAM {:.0}%"),
    ("Resolución de trabajo: {}×{}", "Working resolution: {}×{}"),
    ("Resultados en {}", "Results in {}"),
    ("Salida {number}", "Output {number}"),
    ("Salida {number} creada", "Output {number} created"),
    (
        "Salida en pantalla {} a pantalla completa",
        "Output on screen {} fullscreen",
    ),
    (
        "Seleccionado para preview: {} (pulsa el thumbnail para lanzar)",
        "Selected for preview: {} (click thumbnail to launch)",
    ),
    ("Sin resultados en {scope}", "No results in {scope}"),
    ("Última: {}", "Latest: {}"),
    ("Último MIDI: {last}", "Last MIDI: {last}"),
    ("Último OSC: {last}", "Last OSC: {last}"),
    ("VÍDEO {:.0} FPS", "VIDEO {:.0} FPS"),
];

fn dictionary() -> &'static HashMap<&'static str, &'static str> {
    static MAP: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    MAP.get_or_init(|| EN.iter().copied().collect())
}

/// Traduce un literal estático de la interfaz.
#[must_use]
pub fn t(es: &'static str) -> &'static str {
    if language() == Language::Es {
        return es;
    }
    dictionary().get(es).copied().unwrap_or(es)
}

/// Traduce una cadena de interfaz, exacta o con placeholders formateados.
#[must_use]
pub fn tr(text: &str) -> String {
    if language() == Language::Es {
        return text.to_owned();
    }
    if let Some(en) = dictionary().get(text) {
        return (*en).to_owned();
    }
    for (es, en) in TEMPLATES {
        if let Some(translated) = match_template(es, en, text) {
            return translated;
        }
    }
    text.to_owned()
}

fn template_literals(template: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut chars = template.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '{' {
            if chars.peek() == Some(&'{') {
                chars.next();
                current.push('{');
                continue;
            }
            parts.push(std::mem::take(&mut current));
            for inner in chars.by_ref() {
                if inner == '}' {
                    break;
                }
            }
        } else if c == '}' {
            if chars.peek() == Some(&'}') {
                chars.next();
            }
            current.push('}');
        } else {
            current.push(c);
        }
    }
    parts.push(current);
    parts
}

fn match_template(es: &str, en: &str, text: &str) -> Option<String> {
    if !es.contains('{') {
        return None;
    }
    let parts = template_literals(es);
    if parts.len() < 2 && !es.contains('{') {
        return None;
    }
    // Separar literales y valores capturados.
    let mut rest = text;
    let mut values: Vec<String> = Vec::new();
    if let Some(first) = parts.first()
        && !first.is_empty()
    {
        rest = rest.strip_prefix(first.as_str())?;
    }
    for (index, part) in parts.iter().enumerate().skip(1) {
        let is_last = index + 1 == parts.len();
        if is_last {
            if part.is_empty() {
                values.push(rest.to_owned());
                rest = "";
            } else {
                let value = rest.strip_suffix(part.as_str())?;
                values.push(value.to_owned());
                rest = "";
            }
        } else if part.is_empty() {
            values.push(String::new());
        } else {
            let pos = rest.find(part.as_str())?;
            values.push(rest[..pos].to_owned());
            rest = &rest[pos + part.len()..];
        }
    }
    if !rest.is_empty() {
        return None;
    }
    // Reconstruir la plantilla inglesa con los valores capturados en orden.
    let mut out = String::new();
    let mut chars = en.chars().peekable();
    let mut value_index = 0;
    while let Some(c) = chars.next() {
        if c == '{' {
            if chars.peek() == Some(&'{') {
                chars.next();
                out.push('{');
                continue;
            }
            for inner in chars.by_ref() {
                if inner == '}' {
                    break;
                }
            }
            out.push_str(values.get(value_index).map_or("", String::as_str));
            value_index += 1;
        } else if c == '}' {
            if chars.peek() == Some(&'}') {
                chars.next();
            }
            out.push('}');
        } else {
            out.push(c);
        }
    }
    if value_index > values.len() {
        // La plantilla inglesa pide más valores de los capturados.
        return None;
    }
    Some(out)
}

/// Como `format!`, pero traduce la cadena resultante a inglés.
#[macro_export]
macro_rules! trf {
    ($fmt:literal $(, $arg:expr)* $(,)?) => {
        $crate::i18n::tr(&format!($fmt $(, $arg)*))
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn badge_and_serde() {
        assert_eq!(Language::Es.badge(), "ES");
        assert_eq!(Language::En.badge(), "EN");
        let en: Language = serde_json::from_str("\"en\"").expect("serde en");
        assert_eq!(en, Language::En);
    }

    #[test]
    fn dictionary_contains_common_labels() {
        assert_eq!(dictionary().get("Guardar").copied(), Some("Save"));
        assert_eq!(dictionary().get("Ajustes").copied(), Some("Settings"));
    }

    #[test]
    fn template_matcher_keeps_values_in_order() {
        let result = match_template("Capa {} · Col {}", "Layer {} · Col {}", "Capa 2 · Col 3");
        assert_eq!(result.as_deref(), Some("Layer 2 · Col 3"));
        assert_eq!(match_template("Capa {}", "Layer {}", "otra cosa"), None);
    }
}
