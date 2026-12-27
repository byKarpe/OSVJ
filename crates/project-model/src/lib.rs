//! Modelo de dominio serializable: composición, decks, capas, clips, parámetros
//! de efectos y mapeo de salidas.
//!
//! # Responsabilidad
//!
//! Definir el documento del proyecto y sus invariantes, sin ninguna dependencia
//! de GPU, dispositivos, hilos o sistema operativo.
//!
//! # Reglas
//!
//! - Cero dependencias de otros crates del workspace.
//! - Nada de estado efímero de ejecución (posición de reproducción, texturas,
//!   handles de dispositivo): ese estado vive en los motores.
//! - Todo cambio de estado pasa por un comando reversible.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Versión del esquema del documento. Se incrementa con cada cambio incompatible.
pub const SCHEMA_VERSION: u32 = 2;

/// Columnas de la rejilla de clips.
pub const COLUMNS: usize = 8;

/// Número de capas por defecto.
pub const LAYERS: usize = 4;

/// Efectos simultáneos por capa.
pub const EFFECT_SLOTS: usize = 2;

// ---------------------------------------------------------------------------
// Enumeraciones de dominio
// ---------------------------------------------------------------------------

/// Alineación de un disparo al reloj musical.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Quantize {
    /// Sin espera: el clip entra al instante.
    #[default]
    Off,
    /// Siguiente beat.
    Beat,
    /// Siguiente compás (4 beats).
    Bar,
    /// Siguiente bloque de 2 compases.
    TwoBars,
}

impl Quantize {
    /// Número de beats a los que alinear, o `None` si no hay cuantización.
    #[must_use]
    pub fn beats(self) -> Option<f64> {
        match self {
            Self::Off => None,
            Self::Beat => Some(1.0),
            Self::Bar => Some(4.0),
            Self::TwoBars => Some(8.0),
        }
    }

    /// Etiqueta para la interfaz.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Beat => "1 beat",
            Self::Bar => "1 compás",
            Self::TwoBars => "2 compases",
        }
    }
}

/// Modo de mezcla de una capa sobre el resultado acumulado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum BlendMode {
    /// Mezcla alfa normal.
    #[default]
    Normal,
    /// Suma con saturación.
    Add,
    /// Multiplica el color del destino por el de la fuente.
    Multiply,
    /// `1 - (1-a)(1-b)`, aclarado suave.
    Screen,
    /// Conserva el canal más oscuro de cada píxel.
    Darken,
    /// Conserva el canal más claro de cada píxel.
    Lighten,
    /// Superpone contraste según el destino.
    Overlay,
    /// Diferencia absoluta entre capas.
    Difference,
    /// Diferencia invertida, sin llegar al blanco.
    Exclusion,
    /// Aclara el destino según la fuente (color dodge).
    ColorDodge,
    /// Oscurece el destino según la fuente (color burn).
    ColorBurn,
    /// Luz fuerte: contraste duro según la fuente.
    HardLight,
    /// Luz suave: contraste suave según la fuente.
    SoftLight,
}

impl BlendMode {
    /// Etiqueta para la interfaz.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Normal => "Normal",
            Self::Add => "Sumar",
            Self::Multiply => "Multiplicar",
            Self::Screen => "Trama",
            Self::Darken => "Oscurecer",
            Self::Lighten => "Aclarar",
            Self::Overlay => "Superponer",
            Self::Difference => "Diferencia",
            Self::Exclusion => "Exclusión",
            Self::ColorDodge => "Sobreexponer",
            Self::ColorBurn => "Subexponer",
            Self::HardLight => "Luz dura",
            Self::SoftLight => "Luz suave",
        }
    }

    /// Todas las variantes, en orden de presentación.
    #[must_use]
    pub const fn all() -> [Self; 13] {
        [
            Self::Normal,
            Self::Add,
            Self::Multiply,
            Self::Screen,
            Self::Darken,
            Self::Lighten,
            Self::Overlay,
            Self::Difference,
            Self::Exclusion,
            Self::ColorDodge,
            Self::ColorBurn,
            Self::HardLight,
            Self::SoftLight,
        ]
    }
}

/// Lado del crossfader al que responde una capa.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum CrossfaderSide {
    /// Mezcla A (activa con el crossfader a la izquierda).
    A,
    /// Mezcla B (activa con el crossfader a la derecha).
    B,
    /// No responde al crossfader.
    #[default]
    Off,
}

impl CrossfaderSide {
    /// Etiqueta para la interfaz.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::A => "A",
            Self::B => "B",
            Self::Off => "—",
        }
    }
}

/// Curva de una transición de clip.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Easing {
    /// Interpolación lineal.
    Linear,
    /// Suavizado de entrada y salida.
    #[default]
    Smooth,
    /// Entrada lenta, salida rápida.
    EaseIn,
    /// Entrada rápida, salida lenta.
    EaseOut,
}

impl Easing {
    /// Etiqueta para la interfaz.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Linear => "Lineal",
            Self::Smooth => "Suave",
            Self::EaseIn => "Entrada",
            Self::EaseOut => "Salida",
        }
    }

    /// Todas las variantes, en orden de presentación.
    #[must_use]
    pub const fn all() -> [Self; 4] {
        [Self::Linear, Self::Smooth, Self::EaseIn, Self::EaseOut]
    }

    /// Aplica la curva a un progreso 0 .. 1.
    #[must_use]
    pub fn apply(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Self::Linear => t,
            Self::Smooth => t * t * (3.0 - 2.0 * t),
            Self::EaseIn => t * t,
            Self::EaseOut => 1.0 - (1.0 - t) * (1.0 - t),
        }
    }
}

/// Transición de entrada al disparar un clip en una capa.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TransitionConfig {
    /// Duración en segundos. Cero desactiva la transición.
    #[serde(default = "default_transition")]
    pub duration: f32,
    /// Curva de la transición.
    #[serde(default)]
    pub easing: Easing,
}

fn default_transition() -> f32 {
    0.35
}

impl Default for TransitionConfig {
    fn default() -> Self {
        Self {
            duration: default_transition(),
            easing: Easing::Smooth,
        }
    }
}

/// Forma de onda de un LFO.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum LfoWave {
    /// Seno.
    #[default]
    Sine,
    /// Triángulo.
    Triangle,
    /// Diente de sierra.
    Saw,
    /// Cuadrada.
    Square,
}

impl LfoWave {
    /// Etiqueta para la interfaz.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Sine => "Seno",
            Self::Triangle => "Triángulo",
            Self::Saw => "Sierra",
            Self::Square => "Cuadrada",
        }
    }

    /// Todas las variantes, en orden de presentación.
    #[must_use]
    pub const fn all() -> [Self; 4] {
        [Self::Sine, Self::Triangle, Self::Saw, Self::Square]
    }

    /// Valor bipolar -1 .. 1 para una fase 0 .. 1.
    #[must_use]
    pub fn value(self, phase: f32) -> f32 {
        let phase = phase.rem_euclid(1.0);
        match self {
            Self::Sine => (phase * std::f32::consts::TAU).sin(),
            Self::Triangle => 1.0 - 4.0 * (phase - 0.5).abs(),
            Self::Saw => phase * 2.0 - 1.0,
            Self::Square => {
                if phase < 0.5 {
                    1.0
                } else {
                    -1.0
                }
            }
        }
    }
}

/// Parámetro que modula un LFO.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum LfoTarget {
    /// Sin modulación.
    #[default]
    Off,
    /// Opacidad de la capa.
    Opacity,
    /// Escala de la capa.
    Scale,
    /// Rotación de la capa.
    Rotation,
    /// Parámetro principal de la primera ranura de efecto.
    Effect1,
    /// Parámetro principal de la segunda ranura de efecto.
    Effect2,
}

impl LfoTarget {
    /// Etiqueta para la interfaz.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Sin LFO",
            Self::Opacity => "Opacidad",
            Self::Scale => "Escala",
            Self::Rotation => "Rotación",
            Self::Effect1 => "Efecto 1",
            Self::Effect2 => "Efecto 2",
        }
    }

    /// Todas las variantes, en orden de presentación.
    #[must_use]
    pub const fn all() -> [Self; 6] {
        [
            Self::Off,
            Self::Opacity,
            Self::Scale,
            Self::Rotation,
            Self::Effect1,
            Self::Effect2,
        ]
    }
}

/// Oscilador de baja frecuencia sincronizado al reloj musical.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LfoConfig {
    /// Forma de onda.
    #[serde(default)]
    pub wave: LfoWave,
    /// Parámetro modulado.
    #[serde(default)]
    pub target: LfoTarget,
    /// Periodo en beats (0.25 .. 64).
    #[serde(default = "default_lfo_rate")]
    pub rate_beats: f32,
    /// Profundidad 0 .. 1.
    #[serde(default = "default_lfo_depth")]
    pub depth: f32,
    /// Desfase 0 .. 1 del ciclo.
    #[serde(default)]
    pub phase: f32,
}

fn default_lfo_rate() -> f32 {
    4.0
}

fn default_lfo_depth() -> f32 {
    0.5
}

impl Default for LfoConfig {
    fn default() -> Self {
        Self {
            wave: LfoWave::Sine,
            target: LfoTarget::Off,
            rate_beats: default_lfo_rate(),
            depth: default_lfo_depth(),
            phase: 0.0,
        }
    }
}

impl LfoConfig {
    /// Valor bipolar para una posición musical en beats.
    #[must_use]
    pub fn value(&self, beat: f64) -> f32 {
        if self.target == LfoTarget::Off {
            return 0.0;
        }
        let rate = f64::from(self.rate_beats.clamp(0.25, 64.0));
        let phase = (beat / rate) as f32 + self.phase;
        self.wave.value(phase)
    }
}

/// Modo del piloto automático.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum AutopilotMode {
    /// Recorre las columnas en orden.
    #[default]
    Sequential,
    /// Elige una columna al azar.
    Random,
}

impl AutopilotMode {
    /// Etiqueta para la interfaz.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Sequential => "Secuencial",
            Self::Random => "Aleatorio",
        }
    }
}

/// Piloto automático: dispara columnas cada N beats.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AutopilotConfig {
    /// Activado.
    #[serde(default)]
    pub enabled: bool,
    /// Intervalo entre disparos, en beats (1 .. 256).
    #[serde(default = "default_autopilot_interval")]
    pub interval_beats: f64,
    /// Orden de las columnas.
    #[serde(default)]
    pub mode: AutopilotMode,
}

fn default_autopilot_interval() -> f64 {
    16.0
}

impl Default for AutopilotConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            interval_beats: default_autopilot_interval(),
            mode: AutopilotMode::Sequential,
        }
    }
}

/// Efecto nativo disponible en esta versión.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EffectKind {
    /// Brillo y contraste.
    BrightnessContrast,
    /// Saturación de color.
    Saturation,
    /// Rotación de matiz.
    HueShift,
    /// Desenfoque de caja.
    Blur,
    /// Pixelado por bloques.
    Pixelate,
    /// Inversión de color.
    Invert,
    /// Tinte de color.
    Tint,
    /// Reducción de niveles (posterizado).
    Posterize,
    /// Simetría radial por segmentos.
    Kaleidoscope,
    /// Separación de canales RGB.
    ChromaShift,
    /// Detección de bordes.
    Edge,
    /// Espejo alrededor de un eje vertical.
    Mirror,
    /// Efecto cargado desde la carpeta `plugins`.
    Plugin,
}

impl EffectKind {
    /// Nombre para la interfaz.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::BrightnessContrast => "Brillo / Contraste",
            Self::Saturation => "Saturación",
            Self::HueShift => "Matiz",
            Self::Blur => "Desenfoque",
            Self::Pixelate => "Pixelado",
            Self::Invert => "Invertir",
            Self::Tint => "Tinte",
            Self::Posterize => "Posterizar",
            Self::Kaleidoscope => "Caleidoscopio",
            Self::ChromaShift => "Separación RGB",
            Self::Edge => "Bordes",
            Self::Mirror => "Espejo",
            Self::Plugin => "Plugin externo",
        }
    }

    /// Nombre del primer parámetro.
    #[must_use]
    pub fn param1_label(self) -> &'static str {
        match self {
            Self::BrightnessContrast => "Brillo",
            Self::Saturation => "Saturación",
            Self::HueShift => "Matiz",
            Self::Blur => "Radio",
            Self::Pixelate => "Bloque",
            Self::Invert => "Mezcla",
            Self::Tint => "Color",
            Self::Posterize => "Niveles",
            Self::Kaleidoscope => "Segmentos",
            Self::ChromaShift => "Separación",
            Self::Edge => "Intensidad",
            Self::Mirror => "Eje",
            Self::Plugin => "Parámetro A",
        }
    }

    /// Nombre del segundo parámetro, si lo tiene.
    #[must_use]
    pub fn param2_label(self) -> Option<&'static str> {
        match self {
            Self::BrightnessContrast => Some("Contraste"),
            Self::Tint => Some("Mezcla"),
            Self::Kaleidoscope => Some("Rotación"),
            Self::Plugin => Some("Parámetro B"),
            _ => None,
        }
    }

    /// Todas las variantes, en orden de presentación.
    #[must_use]
    pub const fn all() -> [Self; 13] {
        [
            Self::BrightnessContrast,
            Self::Saturation,
            Self::HueShift,
            Self::Blur,
            Self::Pixelate,
            Self::Invert,
            Self::Tint,
            Self::Posterize,
            Self::Kaleidoscope,
            Self::ChromaShift,
            Self::Edge,
            Self::Mirror,
            Self::Plugin,
        ]
    }
}

/// Visual generado por el propio programa, sin ficheros externos.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BuiltinVisual {
    /// Manchas de plasma animadas.
    Plasma,
    /// Anillos concéntricos en movimiento.
    Rings,
    /// Franjas diagonales desplazadas.
    Stripes,
    /// Damero en movimiento.
    Checker,
    /// Degradado de color animado.
    Gradient,
    /// Campo de estrellas.
    Starfield,
    /// Ondas verticales.
    Waves,
    /// Espiral radial.
    Spiral,
    /// Barras que siguen el espectro del audio.
    Spectrum,
}

impl BuiltinVisual {
    /// Nombre para la interfaz.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Plasma => "Plasma",
            Self::Rings => "Anillos",
            Self::Stripes => "Franjas",
            Self::Checker => "Damero",
            Self::Gradient => "Degradado",
            Self::Starfield => "Estrellas",
            Self::Waves => "Ondas",
            Self::Spiral => "Espiral",
            Self::Spectrum => "Espectro",
        }
    }

    /// Todas las variantes, en orden de presentación.
    #[must_use]
    pub const fn all() -> [Self; 9] {
        [
            Self::Plasma,
            Self::Rings,
            Self::Stripes,
            Self::Checker,
            Self::Gradient,
            Self::Starfield,
            Self::Waves,
            Self::Spiral,
            Self::Spectrum,
        ]
    }
}

// ---------------------------------------------------------------------------
// Origen de un medio
// ---------------------------------------------------------------------------

/// Procedencia del contenido de un clip.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum MediaSource {
    /// Visual procedural incluido en el programa.
    Builtin(BuiltinVisual),
    /// Imagen fija (PNG, JPEG, WebP).
    Image(PathBuf),
    /// Imagen animada (GIF).
    Animated(PathBuf),
    /// Secuencia de imágenes numeradas en una carpeta.
    Sequence {
        /// Carpeta que contiene los fotogramas.
        dir: PathBuf,
        /// Fotogramas por segundo de reproducción.
        fps: f32,
    },
    /// Vídeo decodificado con `ffmpeg`.
    Video(PathBuf),
    /// Pista de audio reproducida con el motor de audio.
    Audio(PathBuf),
}

impl MediaSource {
    /// Nombre corto para la interfaz.
    #[must_use]
    pub fn display_name(&self) -> String {
        match self {
            Self::Builtin(kind) => kind.label().to_owned(),
            Self::Image(path) | Self::Animated(path) | Self::Video(path) | Self::Audio(path) => {
                path.file_name().map_or_else(
                    || path.display().to_string(),
                    |n| n.to_string_lossy().into_owned(),
                )
            }
            Self::Sequence { dir, .. } => dir.file_name().map_or_else(
                || dir.display().to_string(),
                |n| n.to_string_lossy().into_owned(),
            ),
        }
    }

    /// Ruta en disco, si la hay.
    #[must_use]
    pub fn path(&self) -> Option<&Path> {
        match self {
            Self::Builtin(_) => None,
            Self::Image(p) | Self::Animated(p) | Self::Video(p) | Self::Audio(p) => Some(p),
            Self::Sequence { dir, .. } => Some(dir),
        }
    }

    /// Comprueba que el origen sigue accesible.
    #[must_use]
    pub fn is_available(&self) -> bool {
        match self {
            Self::Builtin(_) => true,
            _ => self.path().is_some_and(Path::exists),
        }
    }

    /// Indica si el origen es una pista de audio.
    #[must_use]
    pub fn is_audio(&self) -> bool {
        matches!(self, Self::Audio(_))
    }

    /// Clave estable para cachés.
    #[must_use]
    pub fn cache_key(&self) -> String {
        match self {
            Self::Builtin(kind) => format!("builtin:{kind:?}"),
            Self::Image(p) => format!("image:{}", p.display()),
            Self::Animated(p) => format!("anim:{}", p.display()),
            Self::Video(p) => format!("video:{}", p.display()),
            Self::Audio(p) => format!("audio:{}", p.display()),
            Self::Sequence { dir, fps } => format!("seq:{}:{fps}", dir.display()),
        }
    }
}

/// Entrada de la biblioteca de medios del proyecto.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MediaEntry {
    /// Nombre visible.
    pub name: String,
    /// Origen del contenido.
    pub source: MediaSource,
}

// ---------------------------------------------------------------------------
// Clips, capas y composición
// ---------------------------------------------------------------------------

/// Clip reproducible dentro de una celda de la rejilla.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Clip {
    /// Nombre visible.
    pub name: String,
    /// Contenido del clip.
    pub source: MediaSource,
    /// Velocidad de reproducción (0.1 – 4.0).
    #[serde(default = "one")]
    pub speed: f32,
    /// Repetir al terminar.
    #[serde(default = "yes")]
    pub loop_play: bool,
}

fn one() -> f32 {
    1.0
}

fn yes() -> bool {
    true
}

impl Clip {
    /// Crea un clip a partir de un origen.
    #[must_use]
    pub fn new(source: MediaSource) -> Self {
        Self {
            name: source.display_name(),
            source,
            speed: 1.0,
            loop_play: true,
        }
    }
}

/// Transformación 2D de una capa.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TransformConfig {
    /// Desplazamiento horizontal normalizado (-1 .. 1).
    #[serde(default)]
    pub x: f32,
    /// Desplazamiento vertical normalizado (-1 .. 1).
    #[serde(default)]
    pub y: f32,
    /// Escala (0.1 .. 4).
    #[serde(default = "one")]
    pub scale: f32,
    /// Rotación en grados.
    #[serde(default)]
    pub rotation: f32,
}

impl Default for TransformConfig {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            scale: 1.0,
            rotation: 0.0,
        }
    }
}

/// Configuración de una ranura de efecto.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EffectConfig {
    /// Efecto seleccionado.
    pub kind: EffectKind,
    /// Activado o en bypass.
    pub enabled: bool,
    /// Parámetro principal, normalizado 0 .. 1.
    pub amount: f32,
    /// Parámetro secundario, normalizado 0 .. 1.
    pub amount2: f32,
    /// Nombre del plugin cuando `kind` es [`EffectKind::Plugin`].
    #[serde(default)]
    pub plugin: Option<String>,
}

impl EffectConfig {
    /// Ranura vacía (desactivada) con el efecto indicado.
    #[must_use]
    pub fn new(kind: EffectKind) -> Self {
        Self {
            kind,
            enabled: false,
            amount: 0.5,
            amount2: 0.5,
            plugin: None,
        }
    }
}

/// Forma de la máscara de una capa.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum MaskShape {
    /// Sin máscara.
    #[default]
    Off,
    /// Rectángulo centrado.
    Rect,
    /// Elipse centrada.
    Ellipse,
}

impl MaskShape {
    /// Nombre para la interfaz.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Sin máscara",
            Self::Rect => "Rectángulo",
            Self::Ellipse => "Elipse",
        }
    }
}

/// Máscara aplicada a una capa antes de mezclarla.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MaskConfig {
    /// Forma.
    #[serde(default)]
    pub shape: MaskShape,
    /// Tamaño relativo al frame (1 = cubre todo el ancho/alto).
    #[serde(default = "one")]
    pub size: f32,
    /// Suavizado del borde, fracción del radio (0 .. 0.9).
    #[serde(default)]
    pub feather: f32,
    /// Invierte la máscara.
    #[serde(default)]
    pub invert: bool,
    /// Centro horizontal normalizado.
    #[serde(default = "half")]
    pub x: f32,
    /// Centro vertical normalizado.
    #[serde(default = "half")]
    pub y: f32,
}

fn half() -> f32 {
    0.5
}

impl Default for MaskConfig {
    fn default() -> Self {
        Self {
            shape: MaskShape::Off,
            size: 1.0,
            feather: 0.1,
            invert: false,
            x: 0.5,
            y: 0.5,
        }
    }
}

/// Capa de composición.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Layer {
    /// Nombre visible.
    pub name: String,
    /// Opacidad 0 .. 1.
    #[serde(default = "one")]
    pub opacity: f32,
    /// Visibilidad.
    #[serde(default = "yes")]
    pub visible: bool,
    /// Modo de mezcla.
    #[serde(default)]
    pub blend: BlendMode,
    /// Transformación.
    #[serde(default)]
    pub transform: TransformConfig,
    /// Lado del crossfader.
    #[serde(default)]
    pub crossfade: CrossfaderSide,
    /// Transición de entrada al disparar un clip nuevo.
    #[serde(default)]
    pub transition: TransitionConfig,
    /// Oscilador de baja frecuencia aplicado a la capa.
    #[serde(default)]
    pub lfo: LfoConfig,
    /// Máscara de la capa.
    #[serde(default)]
    pub mask: MaskConfig,
    /// Ranuras de efectos.
    #[serde(default = "default_effects")]
    pub effects: Vec<EffectConfig>,
    /// Una entrada por columna.
    #[serde(default)]
    pub clips: Vec<Option<Clip>>,
}

fn default_effects() -> Vec<EffectConfig> {
    vec![
        EffectConfig::new(EffectKind::Saturation),
        EffectConfig::new(EffectKind::Blur),
    ]
}

impl Layer {
    /// Capa vacía con el nombre indicado.
    #[must_use]
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            opacity: 1.0,
            visible: true,
            blend: BlendMode::Normal,
            transform: TransformConfig::default(),
            crossfade: CrossfaderSide::Off,
            transition: TransitionConfig::default(),
            lfo: LfoConfig::default(),
            mask: MaskConfig::default(),
            effects: default_effects(),
            clips: vec![None; COLUMNS],
        }
    }
}

/// Rectángulo normalizado [x, y, ancho, alto] en 0 .. 1.
pub type Rect01 = [f32; 4];

/// Rectángulo en píxeles [x, y, ancho, alto].
pub type RectPx = [f32; 4];

/// Forma del área que ocupa un corte en el lienzo de salida.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SliceShape {
    /// Rectángulo (pantallas LED rectangulares y proyección normal).
    #[default]
    Rect,
    /// Elipse (pantallas circulares, aros y óvalos).
    Ellipse,
}

/// Corte (slice) de una salida: qué parte de la composición va a qué zona de la pantalla.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SliceConfig {
    /// Nombre visible.
    pub name: String,
    /// Activado.
    #[serde(default = "yes")]
    pub enabled: bool,
    /// Recorte de la composición de origen (normalizado).
    #[serde(default = "full_rect")]
    pub src: Rect01,
    /// Destino en el lienzo de salida (píxeles).
    pub dst: RectPx,
    /// Opacidad.
    #[serde(default = "one")]
    pub opacity: f32,
    /// Suavizado de bordes como fracción del tamaño del corte (0 .. 0.5).
    #[serde(default)]
    pub softness: f32,
    /// Desplazamiento de cada esquina del destino (TL, TR, BR, BL; x e y).
    ///
    /// Se expresa como fracción del ancho/alto del corte y permite hacer
    /// corrección de perspectiva (keystone) por proyector.
    #[serde(default)]
    pub warp: [f32; 8],
    /// Forma del área del corte.
    #[serde(default)]
    pub shape: SliceShape,
    /// Redondeo de esquinas para `shape = rect` (0 .. 0.5 del lado menor).
    #[serde(default)]
    pub corner: f32,
}

fn full_rect() -> Rect01 {
    [0.0, 0.0, 1.0, 1.0]
}

/// Una salida física o virtual.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OutputConfig {
    /// Nombre visible.
    pub name: String,
    /// Ancho del lienzo en píxeles.
    pub width: u32,
    /// Alto del lienzo en píxeles.
    pub height: u32,
    /// Superponer patrón de prueba.
    #[serde(default)]
    pub test_pattern: bool,
    /// Cortes que componen la salida.
    #[serde(default)]
    pub slices: Vec<SliceConfig>,
    /// Efecto global aplicado al lienzo completo después de los cortes.
    #[serde(default)]
    pub effect: Option<EffectConfig>,
    /// Monitor en el que se abre la salida a pantalla completa.
    ///
    /// `None` deja la salida como ventana normal. El índice sigue el orden de
    /// monitores del sistema (0 = primero).
    #[serde(default)]
    pub monitor: Option<usize>,
}

impl OutputConfig {
    /// Salida con un único corte a pantalla completa.
    #[must_use]
    pub fn full_frame(name: &str, width: u32, height: u32) -> Self {
        Self {
            name: name.to_owned(),
            width,
            height,
            test_pattern: false,
            slices: vec![SliceConfig {
                name: "Pantalla completa".to_owned(),
                enabled: true,
                src: full_rect(),
                dst: [0.0, 0.0, width as f32, height as f32],
                opacity: 1.0,
                softness: 0.0,
                warp: [0.0; 8],
                shape: SliceShape::Rect,
                corner: 0.0,
            }],
            effect: None,
            monitor: None,
        }
    }
}

/// Documento completo del proyecto.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Composition {
    /// Versión del esquema.
    pub schema_version: u32,
    /// Nombre del proyecto.
    #[serde(default)]
    pub name: String,
    /// Tempo en beats por minuto.
    #[serde(default = "default_bpm")]
    pub bpm: f64,
    /// Cuantización de los disparos.
    #[serde(default)]
    pub quantize: Quantize,
    /// Posición del crossfader, 0 = A, 1 = B.
    #[serde(default)]
    pub crossfader: f32,
    /// Opacidad maestra, 0 .. 1.
    #[serde(default = "one")]
    pub master_opacity: f32,
    /// Piloto automático de columnas.
    #[serde(default)]
    pub autopilot: AutopilotConfig,
    /// Capas, de abajo arriba.
    #[serde(default)]
    pub layers: Vec<Layer>,
    /// Biblioteca de medios.
    #[serde(default)]
    pub media: Vec<MediaEntry>,
    /// Salidas configuradas.
    #[serde(default)]
    pub outputs: Vec<OutputConfig>,
    /// Salida seleccionada en el editor.
    #[serde(default)]
    pub selected_output: usize,
}

fn default_bpm() -> f64 {
    120.0
}

impl Composition {
    /// Proyecto vacío con la forma por defecto.
    #[must_use]
    pub fn empty(name: &str) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            name: name.to_owned(),
            bpm: 120.0,
            quantize: Quantize::Bar,
            crossfader: 0.0,
            master_opacity: 1.0,
            autopilot: AutopilotConfig::default(),
            layers: (1..=LAYERS)
                .map(|i| Layer::new(&format!("Capa {i}")))
                .collect(),
            media: Vec::new(),
            outputs: vec![OutputConfig::full_frame("Salida 1", 1280, 720)],
            selected_output: 0,
        }
    }

    /// Proyecto de demostración con visuales generados, listo para mezclar.
    #[must_use]
    pub fn demo() -> Self {
        let mut comp = Self::empty("Demo");
        comp.quantize = Quantize::Bar;

        let rows = [
            [
                BuiltinVisual::Plasma,
                BuiltinVisual::Rings,
                BuiltinVisual::Stripes,
                BuiltinVisual::Checker,
                BuiltinVisual::Gradient,
                BuiltinVisual::Starfield,
                BuiltinVisual::Waves,
                BuiltinVisual::Spiral,
            ],
            [
                BuiltinVisual::Gradient,
                BuiltinVisual::Waves,
                BuiltinVisual::Plasma,
                BuiltinVisual::Starfield,
                BuiltinVisual::Rings,
                BuiltinVisual::Checker,
                BuiltinVisual::Spiral,
                BuiltinVisual::Stripes,
            ],
            [
                BuiltinVisual::Starfield,
                BuiltinVisual::Spiral,
                BuiltinVisual::Rings,
                BuiltinVisual::Waves,
                BuiltinVisual::Stripes,
                BuiltinVisual::Gradient,
                BuiltinVisual::Checker,
                BuiltinVisual::Plasma,
            ],
        ];

        for (row, visuals) in rows.iter().enumerate() {
            for (col, visual) in visuals.iter().enumerate() {
                comp.layers[row].clips[col] = Some(Clip::new(MediaSource::Builtin(*visual)));
            }
        }

        // Capa 2 semitransparente y en el lado B para que el crossfader haga algo.
        comp.layers[1].opacity = 0.55;
        comp.layers[1].crossfade = CrossfaderSide::B;
        // Capa 3 desactivada al arrancar, lista para que el usuario la use.
        comp.layers[2].visible = false;
        comp.layers[2].crossfade = CrossfaderSide::Off;

        for visual in BuiltinVisual::all() {
            comp.media.push(MediaEntry {
                name: visual.label().to_owned(),
                source: MediaSource::Builtin(visual),
            });
        }

        comp.outputs = vec![OutputConfig::full_frame("Salida 1", 1280, 720)];
        comp
    }

    /// Rellena capas y columnas que falten (proyectos antiguos o editados a mano).
    pub fn normalize(&mut self) {
        while self.layers.len() < LAYERS {
            let index = self.layers.len() + 1;
            self.layers.push(Layer::new(&format!("Capa {index}")));
        }
        for layer in &mut self.layers {
            while layer.clips.len() < COLUMNS {
                layer.clips.push(None);
            }
            layer.clips.truncate(COLUMNS.max(layer.clips.len()));
            while layer.effects.len() < EFFECT_SLOTS {
                layer
                    .effects
                    .push(EffectConfig::new(EffectKind::Saturation));
            }
            layer.transition.duration = layer.transition.duration.clamp(0.0, 10.0);
            layer.lfo.rate_beats = layer.lfo.rate_beats.clamp(0.25, 64.0);
            layer.lfo.depth = layer.lfo.depth.clamp(0.0, 1.0);
            layer.lfo.phase = layer.lfo.phase.rem_euclid(1.0);
        }
        if self.outputs.is_empty() {
            self.outputs
                .push(OutputConfig::full_frame("Salida 1", 1280, 720));
        }
        if self.selected_output >= self.outputs.len() {
            self.selected_output = 0;
        }
        self.bpm = self.bpm.clamp(40.0, 240.0);
        self.crossfader = self.crossfader.clamp(0.0, 1.0);
        self.master_opacity = self.master_opacity.clamp(0.0, 1.0);
        self.autopilot.interval_beats = self.autopilot.interval_beats.clamp(1.0, 256.0);
        self.schema_version = SCHEMA_VERSION;
    }

    /// Añade un medio a la biblioteca si no estaba ya.
    pub fn add_media(&mut self, source: MediaSource) -> usize {
        if let Some(index) = self.media.iter().position(|m| m.source == source) {
            return index;
        }
        let name = source.display_name();
        self.media.push(MediaEntry { name, source });
        self.media.len() - 1
    }

    /// Clip de una celda.
    #[must_use]
    pub fn clip(&self, layer: usize, column: usize) -> Option<&Clip> {
        self.layers.get(layer)?.clips.get(column)?.as_ref()
    }

    /// Instala un clip en una celda.
    pub fn set_clip(&mut self, layer: usize, column: usize, clip: Option<Clip>) {
        if let Some(l) = self.layers.get_mut(layer)
            && let Some(slot) = l.clips.get_mut(column)
        {
            *slot = clip;
        }
    }

    /// Intercambia los clips de dos celdas.
    ///
    /// Devuelve `false` sin tocar nada si es la misma celda o si alguna de
    /// las dos está fuera de rango; `true` tras el intercambio.
    pub fn swap_clips(&mut self, a: (usize, usize), b: (usize, usize)) -> bool {
        if a == b || a.0 >= self.layers.len() || b.0 >= self.layers.len() {
            return false;
        }
        if a.0 == b.0 {
            let clips = &mut self.layers[a.0].clips;
            if a.1 < clips.len() && b.1 < clips.len() {
                clips.swap(a.1, b.1);
                return true;
            }
            return false;
        }
        let (lo, hi) = if a.0 < b.0 { (a, b) } else { (b, a) };
        let (first, rest) = self.layers.split_at_mut(hi.0);
        let layer_lo = &mut first[lo.0];
        let layer_hi = &mut rest[0];
        if lo.1 < layer_lo.clips.len() && hi.1 < layer_hi.clips.len() {
            std::mem::swap(&mut layer_lo.clips[lo.1], &mut layer_hi.clips[hi.1]);
            true
        } else {
            false
        }
    }

    /// Salida seleccionada, si existe.
    #[must_use]
    pub fn selected_output_ref(&self) -> Option<&OutputConfig> {
        self.outputs.get(self.selected_output)
    }

    /// Cuenta de clips instalados.
    #[must_use]
    pub fn clip_count(&self) -> usize {
        self.layers
            .iter()
            .flat_map(|l| l.clips.iter())
            .filter(|c| c.is_some())
            .count()
    }
}

impl Default for Composition {
    fn default() -> Self {
        Self::demo()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demo_has_shape_and_content() {
        let comp = Composition::demo();
        assert_eq!(comp.layers.len(), LAYERS);
        assert!(comp.layers.iter().all(|l| l.clips.len() == COLUMNS));
        assert!(comp.clip_count() >= COLUMNS * 3);
        assert_eq!(comp.outputs.len(), 1);
        assert_eq!(comp.schema_version, SCHEMA_VERSION);
    }

    #[test]
    fn normalize_pads_short_layers() {
        let mut comp = Composition::empty("x");
        comp.layers.truncate(2);
        comp.layers[0].clips.truncate(3);
        comp.normalize();
        assert_eq!(comp.layers.len(), LAYERS);
        assert_eq!(comp.layers[0].clips.len(), COLUMNS);
    }

    #[test]
    fn media_deduplicates_sources() {
        let mut comp = Composition::empty("x");
        let a = comp.add_media(MediaSource::Builtin(BuiltinVisual::Plasma));
        let b = comp.add_media(MediaSource::Builtin(BuiltinVisual::Plasma));
        assert_eq!(a, b);
        assert_eq!(comp.media.len(), 1);
    }

    #[test]
    fn quantize_beats_are_consistent() {
        assert_eq!(Quantize::Off.beats(), None);
        assert_eq!(Quantize::Beat.beats(), Some(1.0));
        assert_eq!(Quantize::Bar.beats(), Some(4.0));
        assert_eq!(Quantize::TwoBars.beats(), Some(8.0));
    }

    #[test]
    fn easing_curves_cover_full_range() {
        for easing in Easing::all() {
            assert!((easing.apply(0.0) - 0.0).abs() < 1e-6);
            assert!((easing.apply(1.0) - 1.0).abs() < 1e-6);
            let mid = easing.apply(0.5);
            assert!((0.0..=1.0).contains(&mid));
        }
    }

    #[test]
    fn lfo_reaches_both_extremes() {
        let lfo = LfoConfig {
            wave: LfoWave::Sine,
            target: LfoTarget::Opacity,
            rate_beats: 4.0,
            depth: 1.0,
            phase: 0.0,
        };
        let values: Vec<f32> = (0..8).map(|i| lfo.value(f64::from(i))).collect();
        assert!(values.iter().any(|v| *v > 0.9));
        assert!(values.iter().any(|v| *v < -0.9));
        assert!(lfo.value(0.0).abs() < 1e-6);
    }

    #[test]
    fn blend_modes_have_unique_labels() {
        let labels: Vec<&str> = BlendMode::all().iter().map(|m| m.label()).collect();
        let mut sorted = labels.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(labels.len(), 13);
        assert_eq!(sorted.len(), labels.len());
    }

    #[test]
    fn new_effects_have_parameters() {
        for kind in EffectKind::all() {
            assert!(!kind.label().is_empty());
            assert!(!kind.param1_label().is_empty());
        }
    }

    #[test]
    fn swap_clips_exchanges_two_cells() {
        let mut comp = Composition::demo();
        let a = comp.clip(0, 0).map(|c| c.name.clone());
        let b = comp.clip(0, 1).map(|c| c.name.clone());
        assert!(comp.swap_clips((0, 0), (0, 1)));
        assert_eq!(comp.clip(0, 0).map(|c| c.name.clone()), b);
        assert_eq!(comp.clip(0, 1).map(|c| c.name.clone()), a);
        assert!(!comp.swap_clips((0, 0), (0, 0)), "misma celda: sin cambio");
        assert!(
            !comp.swap_clips((0, 0), (99, 0)),
            "fuera de rango: sin cambio"
        );
    }
}
