//! Motor LightShow: fixtures, universos DMX, pads de movimiento/efectos,
//! capa temporal de mezcla y salida Art-Net multiuniverso.
//!
//! # Responsabilidad
//!
//! Mantener el documento de show de luces, convertir los pads activos en
//! canales DMX de 512 por universo y enviarlos por Art-Net. La interfaz no
//! calcula DMX: solo elige pads y edita el parcheo.

use crate::chauvet_xpress::{ChauvetXpressBridge, ChauvetXpressStatus};
use crate::usb_dmx::{UsbDmxProtocol, UsbDmxSender};
use crate::{UNIVERSE_CHANNELS, UniverseSender};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Versión del esquema del documento LightShow.
pub const SHOW_SCHEMA_VERSION: u32 = 1;

const TAU: f32 = std::f32::consts::TAU;

// ---------------------------------------------------------------------------
// Perfiles de fixture
// ---------------------------------------------------------------------------

/// Función DMX de un canal dentro de un modo de fixture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ChannelFunction {
    /// Movimiento horizontal grueso.
    Pan,
    /// Movimiento horizontal fino.
    PanFine,
    /// Movimiento vertical grueso.
    Tilt,
    /// Movimiento vertical fino.
    TiltFine,
    /// Intensidad / dimmer.
    Dimmer,
    /// Obturador (0 cerrado, valor abierto o rango de strobe).
    Shutter,
    /// Canal de strobe independiente.
    Strobe,
    /// Rojo.
    Red,
    /// Verde.
    Green,
    /// Azul.
    Blue,
    /// Blanco.
    White,
    /// Ámbar.
    Amber,
    /// Ultravioleta.
    Ultraviolet,
    /// Rueda de color.
    ColorWheel,
    /// Rueda de gobos.
    Gobo,
    /// Prisma.
    Prism,
    /// Enfoque.
    Focus,
    /// Zoom.
    Zoom,
    /// Escarcha / frost.
    Frost,
    /// Velocidad de movimiento.
    Speed,
    /// Efecto / macro.
    Effect,
    /// Macro o preset.
    Macro,
    /// Canal no usado o mantenimiento.
    #[default]
    Other,
}

/// Descripción de un canal DMX dentro de un modo.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ChannelSpec {
    /// Nombre visible del canal.
    pub name: String,
    /// Función que cumple en el motor.
    pub function: ChannelFunction,
    /// Valor que abre el obturador (si aplica).
    #[serde(default)]
    pub open_value: Option<u8>,
    /// Rango DMX `[mín, máx]` que activa strobe (si aplica).
    #[serde(default)]
    pub strobe_range: Option<[u8; 2]>,
}

impl ChannelSpec {
    /// Crea un canal simple sin rangos especiales.
    #[must_use]
    pub fn new(name: &str, function: ChannelFunction) -> Self {
        Self {
            name: name.to_owned(),
            function,
            open_value: None,
            strobe_range: None,
        }
    }

    fn shutter_open(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            function: ChannelFunction::Shutter,
            open_value: Some(255),
            strobe_range: None,
        }
    }
}

/// Modo de canales de un fixture (por ejemplo 10ch, 16ch).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FixtureMode {
    /// Nombre visible del modo.
    pub name: String,
    /// Canales en orden de dirección DMX.
    pub channels: Vec<ChannelSpec>,
}

/// Perfil de fixture: fabricante, modelo y modos de canales.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FixtureProfile {
    /// Identificador estable (`builtin:beam16`, `ofl:...`, `user:...`).
    pub id: String,
    /// Fabricante visible.
    pub manufacturer: String,
    /// Nombre del modelo.
    pub name: String,
    /// Categoría principal.
    pub category: String,
    /// Modos de canales disponibles.
    pub modes: Vec<FixtureMode>,
    /// Origen del perfil (integrado, OFL, usuario).
    #[serde(default)]
    pub source: String,
}

impl FixtureProfile {
    /// Perfil con un único modo.
    #[must_use]
    pub fn single_mode(
        id: &str,
        manufacturer: &str,
        name: &str,
        category: &str,
        mode_name: &str,
        channels: Vec<ChannelSpec>,
        source: &str,
    ) -> Self {
        Self {
            id: id.to_owned(),
            manufacturer: manufacturer.to_owned(),
            name: name.to_owned(),
            category: category.to_owned(),
            modes: vec![FixtureMode {
                name: mode_name.to_owned(),
                channels,
            }],
            source: source.to_owned(),
        }
    }

    /// Canales de un modo, con caída al primer modo si el índice no existe.
    #[must_use]
    pub fn mode(&self, index: usize) -> Option<&FixtureMode> {
        self.modes.get(index).or_else(|| self.modes.first())
    }
}

/// Catálogo de perfiles integrados de uso genérico.
#[must_use]
pub fn builtin_profiles() -> Vec<FixtureProfile> {
    use ChannelFunction::{
        Amber, Blue, ColorWheel, Dimmer, Effect, Focus, Frost, Gobo, Green, Macro, Other, Pan,
        PanFine, Prism, Red, Shutter, Speed, Strobe, Tilt, TiltFine, Ultraviolet, White, Zoom,
    };
    let c = ChannelSpec::new;
    let shutter = |name: &str, open_value: u8, strobe_range: Option<[u8; 2]>| ChannelSpec {
        name: name.to_owned(),
        function: Shutter,
        open_value: Some(open_value),
        strobe_range,
    };

    vec![
        FixtureProfile::single_mode(
            "builtin:beam16",
            "Genérico",
            "Beam 16CH",
            "Moving Head Beam",
            "16 canales",
            vec![
                c("Pan", Pan),
                c("Pan fine", PanFine),
                c("Tilt", Tilt),
                c("Tilt fine", TiltFine),
                c("Velocidad Pan/Tilt", Speed),
                c("Dimmer", Dimmer),
                ChannelSpec::shutter_open("Shutter"),
                c("Strobe", Strobe),
                c("Rueda de color", ColorWheel),
                c("Gobo", Gobo),
                c("Prisma", Prism),
                c("Enfoque", Focus),
                c("Frost", Frost),
                c("Efecto", Effect),
                c("Macro", Macro),
                c("Reservado", Other),
            ],
            "Integrado",
        ),
        FixtureProfile::single_mode(
            "builtin:wash_rgbw",
            "Genérico",
            "Wash RGBW 12CH",
            "Moving Head Wash",
            "12 canales",
            vec![
                c("Pan", Pan),
                c("Pan fine", PanFine),
                c("Tilt", Tilt),
                c("Tilt fine", TiltFine),
                c("Velocidad Pan/Tilt", Speed),
                c("Dimmer", Dimmer),
                ChannelSpec::shutter_open("Shutter"),
                c("Strobe", Strobe),
                c("Rojo", Red),
                c("Verde", Green),
                c("Azul", Blue),
                c("Blanco", White),
            ],
            "Integrado",
        ),
        FixtureProfile::single_mode(
            "builtin:spot_rgbw",
            "Genérico",
            "Spot RGBW 16CH",
            "Moving Head Spot",
            "16 canales",
            vec![
                c("Pan", Pan),
                c("Pan fine", PanFine),
                c("Tilt", Tilt),
                c("Tilt fine", TiltFine),
                c("Velocidad Pan/Tilt", Speed),
                c("Dimmer", Dimmer),
                ChannelSpec::shutter_open("Shutter"),
                c("Strobe", Strobe),
                c("Rojo", Red),
                c("Verde", Green),
                c("Azul", Blue),
                c("Blanco", White),
                c("Gobo", Gobo),
                c("Enfoque", Focus),
                c("Prisma", Prism),
                c("Zoom", Zoom),
            ],
            "Integrado",
        ),
        FixtureProfile::single_mode(
            "builtin:par_rgbw",
            "Genérico",
            "PAR LED RGBW 6CH",
            "PAR LED",
            "6 canales",
            vec![
                c("Dimmer", Dimmer),
                c("Strobe", Strobe),
                c("Rojo", Red),
                c("Verde", Green),
                c("Azul", Blue),
                c("Blanco", White),
            ],
            "Integrado",
        ),
        FixtureProfile::single_mode(
            "builtin:par_rgb",
            "Genérico",
            "PAR LED RGB 4CH",
            "PAR LED",
            "4 canales",
            vec![
                c("Dimmer", Dimmer),
                c("Rojo", Red),
                c("Verde", Green),
                c("Azul", Blue),
            ],
            "Integrado",
        ),
        FixtureProfile::single_mode(
            "builtin:led_bar",
            "Genérico",
            "Barra LED RGBW 4CH",
            "LED Bar",
            "4 canales",
            vec![
                c("Rojo", Red),
                c("Verde", Green),
                c("Azul", Blue),
                c("Blanco", White),
            ],
            "Integrado",
        ),
        FixtureProfile::single_mode(
            "builtin:strobe",
            "Genérico",
            "Strobe LED 2CH",
            "Strobe",
            "2 canales",
            vec![c("Dimmer", Dimmer), c("Strobe", Strobe)],
            "Integrado",
        ),
        FixtureProfile::single_mode(
            "builtin:dimmer",
            "Genérico",
            "Dimmer 1CH",
            "Dimmer",
            "1 canal",
            vec![c("Dimmer", Dimmer)],
            "Integrado",
        ),
        // --- Librería ampliada estilo FreeStyler X2 (equipos reales populares) ---
        FixtureProfile::single_mode(
            "builtin:sharpy_16ch",
            "Clay Paky",
            "Sharpy Beam 16CH",
            "Moving Head Beam",
            "16 canales",
            vec![
                c("Rueda de color", ColorWheel),
                ChannelSpec::shutter_open("Strobe / Shutter"),
                c("Dimmer", Dimmer),
                c("Gobo", Gobo),
                c("Prisma", Prism),
                c("Rotación Prisma", Effect),
                c("Efecto", Effect),
                c("Frost", Frost),
                c("Enfoque", Focus),
                c("Pan", Pan),
                c("Pan fine", PanFine),
                c("Tilt", Tilt),
                c("Tilt fine", TiltFine),
                c("Macro", Macro),
                c("Reset", Other),
                c("Lámpara", Other),
            ],
            "Integrado · FreeStyler",
        ),
        FixtureProfile::single_mode(
            "builtin:beam_7r_16ch",
            "Genérico Stage",
            "Beam 7R 230W 16CH",
            "Moving Head Beam",
            "16 canales",
            vec![
                c("Rueda de color", ColorWheel),
                c("Strobe", Strobe),
                c("Dimmer", Dimmer),
                c("Gobo", Gobo),
                c("Prisma", Prism),
                c("Rotación Prisma", Effect),
                c("Frost", Frost),
                c("Enfoque", Focus),
                c("Pan", Pan),
                c("Pan fine", PanFine),
                c("Tilt", Tilt),
                c("Tilt fine", TiltFine),
                c("Velocidad Pan/Tilt", Speed),
                c("Macro", Macro),
                c("Reset", Other),
                c("Lámpara", Other),
            ],
            "Integrado · FreeStyler",
        ),
        FixtureProfile::single_mode(
            "builtin:beam_9r_16ch",
            "Genérico Stage",
            "Beam 9R 260W 16CH",
            "Moving Head Beam",
            "16 canales",
            vec![
                c("Pan", Pan),
                c("Pan fine", PanFine),
                c("Tilt", Tilt),
                c("Tilt fine", TiltFine),
                c("Velocidad", Speed),
                c("Dimmer", Dimmer),
                c("Strobe", Strobe),
                c("Rueda de color", ColorWheel),
                c("Gobo", Gobo),
                c("Prisma", Prism),
                c("Rotación Prisma", Effect),
                c("Frost", Frost),
                c("Enfoque", Focus),
                c("Arcoíris", Effect),
                c("Macro", Macro),
                c("Reset / Lámpara", Other),
            ],
            "Integrado · FreeStyler",
        ),
        FixtureProfile::single_mode(
            "builtin:wash_19x15_zoom",
            "Genérico Stage",
            "Wash LED 19×15W Zoom 16CH",
            "Moving Head Wash",
            "16 canales",
            vec![
                c("Pan", Pan),
                c("Pan fine", PanFine),
                c("Tilt", Tilt),
                c("Tilt fine", TiltFine),
                c("Velocidad", Speed),
                c("Zoom", Zoom),
                c("Dimmer", Dimmer),
                c("Strobe", Strobe),
                c("Rojo", Red),
                c("Verde", Green),
                c("Azul", Blue),
                c("Blanco", White),
                c("Rueda de color", ColorWheel),
                c("Macro Color", Macro),
                c("Efecto", Effect),
                c("Reset", Other),
            ],
            "Integrado · FreeStyler",
        ),
        FixtureProfile::single_mode(
            "builtin:wash_7x12_rgbw",
            "Genérico DJ",
            "Mini Wash 7×12W RGBW 14CH",
            "Moving Head Wash",
            "14 canales",
            vec![
                c("Pan", Pan),
                c("Pan fine", PanFine),
                c("Tilt", Tilt),
                c("Tilt fine", TiltFine),
                c("Velocidad", Speed),
                c("Dimmer", Dimmer),
                c("Strobe", Strobe),
                c("Rojo", Red),
                c("Verde", Green),
                c("Azul", Blue),
                c("Blanco", White),
                c("Macro", Macro),
                c("Velocidad Macro", Speed),
                c("Reset", Other),
            ],
            "Integrado · FreeStyler",
        ),
        FixtureProfile::single_mode(
            "builtin:mini_spot_60w",
            "Genérico DJ",
            "Mini Spot LED 60W/90W 11CH",
            "Moving Head Spot",
            "11 canales",
            vec![
                c("Pan", Pan),
                c("Tilt", Tilt),
                c("Rueda de color", ColorWheel),
                c("Gobo", Gobo),
                c("Strobe", Strobe),
                c("Dimmer", Dimmer),
                c("Velocidad", Speed),
                c("Prisma", Prism),
                c("Enfoque", Focus),
                c("Macro", Macro),
                c("Reset", Other),
            ],
            "Integrado · FreeStyler",
        ),
        FixtureProfile::single_mode(
            "builtin:spider_8x3w",
            "Genérico DJ",
            "Spider Mini Beam 8×3W 15CH",
            "Effect",
            "15 canales",
            vec![
                c("Tilt Barra 1", Tilt),
                c("Tilt Barra 2", Pan),
                c("Dimmer", Dimmer),
                c("Strobe", Strobe),
                c("Rojo 1", Red),
                c("Verde 1", Green),
                c("Azul 1", Blue),
                c("Blanco 1", White),
                c("Rojo 2", Red),
                c("Verde 2", Green),
                c("Azul 2", Blue),
                c("Blanco 2", White),
                c("Velocidad", Speed),
                c("Macro", Macro),
                c("Reset", Other),
            ],
            "Integrado · FreeStyler",
        ),
        FixtureProfile::single_mode(
            "builtin:par_rgbwauv_9ch",
            "Genérico Stage",
            "PAR LED 18×12W RGBWA+UV 9CH",
            "PAR LED",
            "9 canales",
            vec![
                c("Dimmer", Dimmer),
                c("Rojo", Red),
                c("Verde", Green),
                c("Azul", Blue),
                c("Blanco", White),
                c("Ámbar", Amber),
                c("Ultravioleta", Ultraviolet),
                c("Strobe", Strobe),
                c("Macro", Macro),
            ],
            "Integrado · FreeStyler",
        ),
        FixtureProfile::single_mode(
            "builtin:par_54x3_7ch",
            "Genérico DJ",
            "PAR LED Flat 54×3W 7CH",
            "PAR LED",
            "7 canales",
            vec![
                c("Dimmer", Dimmer),
                c("Rojo", Red),
                c("Verde", Green),
                c("Azul", Blue),
                c("Strobe", Strobe),
                c("Macro", Macro),
                c("Velocidad", Speed),
            ],
            "Integrado · FreeStyler",
        ),
        FixtureProfile::single_mode(
            "builtin:blinder_4x100",
            "Genérico Stage",
            "Blinder 4×100W COB 8CH",
            "Blinder",
            "8 canales",
            vec![
                c("Dimmer Master", Dimmer),
                c("Strobe", Strobe),
                c("COB 1", Dimmer),
                c("COB 2", Dimmer),
                c("COB 3", Dimmer),
                c("COB 4", Dimmer),
                c("Macro", Macro),
                c("Velocidad", Speed),
            ],
            "Integrado · FreeStyler",
        ),
        FixtureProfile::single_mode(
            "builtin:sunstrip_10ch",
            "Showtec",
            "Sunstrip Active 10CH",
            "LED Bar",
            "10 canales",
            vec![
                c("Lámpara 1", Dimmer),
                c("Lámpara 2", Dimmer),
                c("Lámpara 3", Dimmer),
                c("Lámpara 4", Dimmer),
                c("Lámpara 5", Dimmer),
                c("Lámpara 6", Dimmer),
                c("Lámpara 7", Dimmer),
                c("Lámpara 8", Dimmer),
                c("Lámpara 9", Dimmer),
                c("Lámpara 10", Dimmer),
            ],
            "Integrado · FreeStyler",
        ),
        FixtureProfile::single_mode(
            "builtin:led_bar_pixel_24ch",
            "Genérico Stage",
            "Barra LED Pixel 8 Seg RGB 24CH",
            "LED Bar",
            "24 canales",
            vec![
                c("R1", Red),
                c("G1", Green),
                c("B1", Blue),
                c("R2", Red),
                c("G2", Green),
                c("B2", Blue),
                c("R3", Red),
                c("G3", Green),
                c("B3", Blue),
                c("R4", Red),
                c("G4", Green),
                c("B4", Blue),
                c("R5", Red),
                c("G5", Green),
                c("B5", Blue),
                c("R6", Red),
                c("G6", Green),
                c("B6", Blue),
                c("R7", Red),
                c("G7", Green),
                c("B7", Blue),
                c("R8", Red),
                c("G8", Green),
                c("B8", Blue),
            ],
            "Integrado · FreeStyler",
        ),
        FixtureProfile::single_mode(
            "builtin:atomic_strobe_4ch",
            "Martin",
            "Atomic 3000 Strobe 4CH",
            "Strobe",
            "4 canales",
            vec![
                c("Intensidad", Dimmer),
                c("Duración Flash", Effect),
                c("Velocidad Strobe", Strobe),
                c("Efecto Especial", Macro),
            ],
            "Integrado · FreeStyler",
        ),
        FixtureProfile::single_mode(
            "builtin:hazer_2ch",
            "Genérico Atmos",
            "Hazer / Máquina de Humo 2CH",
            "Hazer / Smoke",
            "2 canales",
            vec![c("Salida Humo", Dimmer), c("Ventilador", Speed)],
            "Integrado · FreeStyler",
        ),
        FixtureProfile::single_mode(
            "builtin:laser_rgb_12ch",
            "Genérico Laser",
            "Láser RGB Show 12CH",
            "Laser",
            "12 canales",
            vec![
                c("Modo", Macro),
                c("Patrón", Gobo),
                c("Posición X", Pan),
                c("Posición Y", Tilt),
                c("Velocidad Escaneo", Speed),
                c("Zoom", Zoom),
                c("Rotación Z", Effect),
                c("Rotación X", Other),
                c("Rotación Y", Other),
                c("Color", ColorWheel),
                c("Dimmer", Dimmer),
                c("Strobe", Strobe),
            ],
            "Integrado · FreeStyler",
        ),
        FixtureProfile::single_mode(
            "builtin:derby_fx_7ch",
            "Genérico DJ",
            "Derby LED FX 7CH",
            "Effect",
            "7 canales",
            vec![
                c("Dimmer", Dimmer),
                c("Rojo", Red),
                c("Verde", Green),
                c("Azul", Blue),
                c("Blanco", White),
                c("Strobe", Strobe),
                c("Rotación Motor", Speed),
            ],
            "Integrado · FreeStyler",
        ),
        // ==================== Chauvet DJ & Chauvet Professional ====================
        FixtureProfile::single_mode(
            "builtin:chauvet_intimidator_spot_260",
            "Chauvet DJ",
            "Intimidator Spot 260 14CH",
            "Moving Head",
            "14 canales",
            vec![
                c("Pan", Pan),
                c("Pan fino", PanFine),
                c("Tilt", Tilt),
                c("Tilt fino", TiltFine),
                c("Pan/Tilt Speed", Speed),
                c("Rueda de color", ColorWheel),
                c("Gobo", Gobo),
                c("Rotación Gobo", Effect),
                c("Prisma", Prism),
                c("Enfoque", Focus),
                c("Dimmer", Dimmer),
                shutter("Shutter / Strobe", 7, Some([8, 215])),
                c("Función / Totem", Macro),
                c("Macro Movimiento", Other),
            ],
            "Integrado · Chauvet DJ",
        ),
        FixtureProfile::single_mode(
            "builtin:chauvet_intimidator_spot_375z",
            "Chauvet DJ",
            "Intimidator Spot 375Z IRC 15CH",
            "Moving Head",
            "15 canales",
            vec![
                c("Pan", Pan),
                c("Pan fino", PanFine),
                c("Tilt", Tilt),
                c("Tilt fino", TiltFine),
                c("Pan/Tilt Speed", Speed),
                c("Rueda de color", ColorWheel),
                c("Gobo", Gobo),
                c("Rotación Gobo", Effect),
                c("Prisma", Prism),
                c("Enfoque", Focus),
                c("Zoom", Zoom),
                c("Dimmer", Dimmer),
                shutter("Shutter / Strobe", 7, Some([8, 215])),
                c("Función / Totem", Macro),
                c("Macro Movimiento", Other),
            ],
            "Integrado · Chauvet DJ",
        ),
        FixtureProfile::single_mode(
            "builtin:chauvet_intimidator_spot_160_ils",
            "Chauvet DJ",
            "Intimidator Spot 160 ILS 11CH",
            "Moving Head",
            "11 canales",
            vec![
                c("Pan", Pan),
                c("Pan fino", PanFine),
                c("Tilt", Tilt),
                c("Tilt fino", TiltFine),
                c("Pan/Tilt Speed", Speed),
                c("Rueda de color", ColorWheel),
                c("Gobo", Gobo),
                c("Dimmer", Dimmer),
                shutter("Shutter / Strobe", 7, Some([8, 215])),
                c("Función / Totem", Macro),
                c("ILS Macro", Other),
            ],
            "Integrado · Chauvet DJ ILS",
        ),
        FixtureProfile::single_mode(
            "builtin:chauvet_intimidator_beam_140sr",
            "Chauvet DJ",
            "Intimidator Beam 140SR 14CH",
            "Beam",
            "14 canales",
            vec![
                c("Pan", Pan),
                c("Pan fino", PanFine),
                c("Tilt", Tilt),
                c("Tilt fino", TiltFine),
                c("Pan/Tilt Speed", Speed),
                c("Rueda de color", ColorWheel),
                shutter("Shutter / Strobe", 7, Some([8, 215])),
                c("Dimmer", Dimmer),
                c("Gobo", Gobo),
                c("Prisma", Prism),
                c("Rotación Prisma", Effect),
                c("Frost", Frost),
                c("Enfoque", Focus),
                c("Función / Totem", Macro),
            ],
            "Integrado · Chauvet DJ",
        ),
        FixtureProfile::single_mode(
            "builtin:chauvet_gigbar_move_ils",
            "Chauvet DJ",
            "GigBAR Move + ILS 11CH",
            "Effect",
            "11 canales",
            vec![
                c("Modo ILS", Macro),
                c("Dimmer General", Dimmer),
                c("Rojo", Red),
                c("Verde", Green),
                c("Azul", Blue),
                c("Blanco", White),
                c("Ultravioleta", Ultraviolet),
                c("Strobe", Strobe),
                c("Pan Moving", Pan),
                c("Tilt Moving", Tilt),
                c("Velocidad", Speed),
            ],
            "Integrado · Chauvet DJ ILS",
        ),
        FixtureProfile::single_mode(
            "builtin:chauvet_slimpar_pro_h",
            "Chauvet DJ",
            "SlimPAR Pro H USB 12CH (RGBAW+UV)",
            "PAR",
            "12 canales",
            vec![
                c("Dimmer", Dimmer),
                c("Rojo", Red),
                c("Verde", Green),
                c("Azul", Blue),
                c("Ámbar", Amber),
                c("Blanco", White),
                c("Ultravioleta", Ultraviolet),
                c("Strobe", Strobe),
                c("Macro Color", ColorWheel),
                c("Programa Auto", Macro),
                c("Velocidad Auto", Speed),
                c("Curva Dimmer", Other),
            ],
            "Integrado · Chauvet DJ",
        ),
        FixtureProfile::single_mode(
            "builtin:chauvet_colorband_pix_m",
            "Chauvet DJ",
            "COLORband PiX-M USB 10CH",
            "LED Bar",
            "10 canales",
            vec![
                c("Tilt", Tilt),
                c("Tilt fino", TiltFine),
                c("Velocidad Tilt", Speed),
                c("Dimmer", Dimmer),
                c("Strobe", Strobe),
                c("Rojo", Red),
                c("Verde", Green),
                c("Azul", Blue),
                c("Programa", Macro),
                c("Velocidad Programa", Effect),
            ],
            "Integrado · Chauvet DJ",
        ),
        FixtureProfile::single_mode(
            "builtin:chauvet_hurricane_haze_4d",
            "Chauvet DJ",
            "Hurricane Haze 4D 2CH",
            "Hazer / Smoke",
            "2 canales",
            vec![c("Salida Humo", Dimmer), c("Ventilador", Speed)],
            "Integrado · Chauvet DJ",
        ),
        FixtureProfile::single_mode(
            "builtin:chauvet_rogue_r2x_wash",
            "Chauvet Professional",
            "Rogue R2X Wash 15CH",
            "Wash",
            "15 canales",
            vec![
                c("Pan", Pan),
                c("Pan fino", PanFine),
                c("Tilt", Tilt),
                c("Tilt fino", TiltFine),
                c("Pan/Tilt Speed", Speed),
                c("Dimmer", Dimmer),
                shutter("Shutter / Strobe", 19, Some([20, 245])),
                c("Rojo", Red),
                c("Verde", Green),
                c("Azul", Blue),
                c("Blanco", White),
                c("Macro Color", ColorWheel),
                c("Zoom", Zoom),
                c("Control", Macro),
                c("Curva", Other),
            ],
            "Integrado · Chauvet Pro",
        ),
        FixtureProfile::single_mode(
            "builtin:chauvet_maverick_mk2_spot",
            "Chauvet Professional",
            "Maverick MK2 Spot 20CH",
            "Moving Head",
            "20 canales",
            vec![
                c("Pan", Pan),
                c("Pan fino", PanFine),
                c("Tilt", Tilt),
                c("Tilt fino", TiltFine),
                c("Pan/Tilt Speed", Speed),
                c("Dimmer", Dimmer),
                shutter("Shutter / Strobe", 7, Some([8, 215])),
                c("Rueda de color", ColorWheel),
                c("Rojo / Cian", Red),
                c("Verde / Magenta", Green),
                c("Azul / Amarillo", Blue),
                c("Gobo 1", Gobo),
                c("Rotación Gobo", Effect),
                c("Prisma", Prism),
                c("Enfoque", Focus),
                c("Zoom", Zoom),
                c("Frost", Frost),
                c("Macro", Macro),
                c("Iris", Other),
                c("Control", Other),
            ],
            "Integrado · Chauvet Pro",
        ),
    ]
}

fn title_case_slug(slug: &str) -> String {
    slug.split('-')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => format!(
                    "{}{}",
                    first.to_uppercase(),
                    chars.as_str().to_ascii_lowercase()
                ),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn guess_function_from_name(name: &str) -> ChannelFunction {
    let lower = name.to_ascii_lowercase();
    if lower.contains("pan") && lower.contains("fine") {
        return ChannelFunction::PanFine;
    }
    if lower.contains("tilt") && lower.contains("fine") {
        return ChannelFunction::TiltFine;
    }
    if lower.contains("pan") && lower.contains("speed") {
        return ChannelFunction::Speed;
    }
    if lower.contains("pan") {
        return ChannelFunction::Pan;
    }
    if lower.contains("tilt") && lower.contains("speed") {
        return ChannelFunction::Speed;
    }
    if lower.contains("tilt") {
        return ChannelFunction::Tilt;
    }
    if lower.contains("dimmer") || lower.contains("intensity") || lower == "master" {
        return ChannelFunction::Dimmer;
    }
    if lower.contains("strobe") || lower.contains("shutter") {
        return ChannelFunction::Shutter;
    }
    if lower.contains("color") && lower.contains("wheel") {
        return ChannelFunction::ColorWheel;
    }
    if lower.contains("gobo") {
        return ChannelFunction::Gobo;
    }
    if lower.contains("prism") {
        return ChannelFunction::Prism;
    }
    if lower.contains("focus") {
        return ChannelFunction::Focus;
    }
    if lower.contains("zoom") {
        return ChannelFunction::Zoom;
    }
    if lower.contains("frost") {
        return ChannelFunction::Frost;
    }
    if lower.contains("red") {
        return ChannelFunction::Red;
    }
    if lower.contains("green") {
        return ChannelFunction::Green;
    }
    if lower.contains("blue") {
        return ChannelFunction::Blue;
    }
    if lower.contains("white") {
        return ChannelFunction::White;
    }
    if lower.contains("amber") {
        return ChannelFunction::Amber;
    }
    if lower.contains("uv") || lower.contains("ultraviolet") {
        return ChannelFunction::Ultraviolet;
    }
    if lower.contains("speed") || lower.contains("time") {
        return ChannelFunction::Speed;
    }
    if lower.contains("effect") || lower.contains("macro") {
        return ChannelFunction::Effect;
    }
    ChannelFunction::Other
}

fn dmx_range_mid(value: &serde_json::Value) -> Option<u8> {
    let range = value.get("dmxRange")?.as_array()?;
    let start = range.first()?.as_u64()? as u32;
    let end = range.get(1)?.as_u64()? as u32;
    Some(((start + end) / 2).min(255) as u8)
}

fn dmx_range_bounds(value: &serde_json::Value) -> Option<[u8; 2]> {
    let range = value.get("dmxRange")?.as_array()?;
    let start = range.first()?.as_u64()?.min(255) as u8;
    let end = range.get(1)?.as_u64()?.min(255) as u8;
    Some([start, end])
}

fn ofl_channel_function(
    name: &str,
    channel: &serde_json::Value,
) -> (ChannelFunction, Option<u8>, Option<[u8; 2]>) {
    let caps: Vec<&serde_json::Value> =
        if let Some(list) = channel.get("capabilities").and_then(|v| v.as_array()) {
            list.iter().collect()
        } else if let Some(single) = channel.get("capability") {
            vec![single]
        } else {
            Vec::new()
        };
    let primary_type = caps
        .first()
        .and_then(|cap| cap.get("type"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    match primary_type {
        "Intensity" => (ChannelFunction::Dimmer, None, None),
        "ColorIntensity" => {
            let color = caps
                .first()
                .and_then(|cap| cap.get("color"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let function = match color.as_str() {
                "red" => ChannelFunction::Red,
                "green" => ChannelFunction::Green,
                "blue" => ChannelFunction::Blue,
                "white" => ChannelFunction::White,
                "amber" => ChannelFunction::Amber,
                "uv" | "ultraviolet" => ChannelFunction::Ultraviolet,
                _ => ChannelFunction::Other,
            };
            (function, None, None)
        }
        "Pan" => (ChannelFunction::Pan, None, None),
        "Tilt" => (ChannelFunction::Tilt, None, None),
        "ShutterStrobe" => {
            let mut open = None;
            let mut strobe = None;
            for cap in &caps {
                let effect = cap
                    .get("shutterEffect")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if effect == "open" && open.is_none() {
                    open = dmx_range_mid(cap);
                }
                if effect.contains("strobe") && strobe.is_none() {
                    strobe = dmx_range_bounds(cap);
                }
            }
            if strobe.is_none() {
                for cap in &caps {
                    if cap.get("type").and_then(|v| v.as_str()) == Some("ShutterStrobe") {
                        let effect = cap
                            .get("shutterEffect")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_ascii_lowercase();
                        if effect.contains("strobe") {
                            strobe = dmx_range_bounds(cap);
                            break;
                        }
                    }
                }
            }
            (ChannelFunction::Shutter, Some(open.unwrap_or(255)), strobe)
        }
        "WheelSlot" => {
            let lower = name.to_ascii_lowercase();
            let function = if lower.contains("gobo") {
                ChannelFunction::Gobo
            } else if lower.contains("color") {
                ChannelFunction::ColorWheel
            } else {
                ChannelFunction::Other
            };
            (function, None, None)
        }
        "Prism" | "PrismRotation" => (ChannelFunction::Prism, None, None),
        "Frost" => (ChannelFunction::Frost, None, None),
        "Focus" => (ChannelFunction::Focus, None, None),
        "Zoom" => (ChannelFunction::Zoom, None, None),
        "EffectDuration" | "Effect" | "EffectSpeed" => (ChannelFunction::Effect, None, None),
        "PanTiltSpeed" | "Speed" | "Time" => (ChannelFunction::Speed, None, None),
        "ColorPreset" => (ChannelFunction::Macro, None, None),
        "NoFunction" => (ChannelFunction::Other, None, None),
        _ => (guess_function_from_name(name), None, None),
    }
}

/// Convierte un fixture de Open Fixture Library (JSON) en un perfil propio.
///
/// `path` es la ruta dentro del repositorio de OFL, por ejemplo
/// `clay-paky/sharpy.json`, y se usa para identificar fabricante y origen.
pub fn profile_from_ofl(path: &str, json_text: &str) -> Result<FixtureProfile, String> {
    let root: serde_json::Value =
        serde_json::from_str(json_text).map_err(|err| format!("OFL: JSON inválido: {err}"))?;
    let name = root
        .get("name")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "OFL: el fixture no tiene nombre".to_owned())?;
    let manufacturer_slug = path.split('/').next().unwrap_or("ofl");
    let manufacturer = title_case_slug(manufacturer_slug);
    let category = root
        .get("categories")
        .and_then(|v| v.as_array())
        .map(|list| {
            list.iter()
                .filter_map(|v| v.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Fixture".to_owned());

    let mut channels: HashMap<String, ChannelSpec> = HashMap::new();
    if let Some(available) = root.get("availableChannels").and_then(|v| v.as_object()) {
        for (channel_name, channel_value) in available {
            let (function, open_value, strobe_range) =
                ofl_channel_function(channel_name, channel_value);
            let spec = ChannelSpec {
                name: channel_name.clone(),
                function,
                open_value,
                strobe_range,
            };
            if let Some(aliases) = channel_value
                .get("fineChannelAliases")
                .and_then(|v| v.as_array())
            {
                let fine_function = match function {
                    ChannelFunction::Pan => ChannelFunction::PanFine,
                    ChannelFunction::Tilt => ChannelFunction::TiltFine,
                    other => other,
                };
                for alias in aliases {
                    if let Some(alias_name) = alias.as_str() {
                        channels.insert(
                            alias_name.to_owned(),
                            ChannelSpec {
                                name: alias_name.to_owned(),
                                function: fine_function,
                                open_value: None,
                                strobe_range: None,
                            },
                        );
                    }
                }
            }
            channels.insert(channel_name.clone(), spec);
        }
    }

    let mut modes = Vec::new();
    if let Some(list) = root.get("modes").and_then(|v| v.as_array()) {
        for (index, mode) in list.iter().enumerate() {
            let mode_name = mode
                .get("name")
                .and_then(|v| v.as_str())
                .map_or_else(|| format!("Modo {}", index + 1), str::to_owned);
            let mut mode_channels = Vec::new();
            if let Some(channel_list) = mode.get("channels").and_then(|v| v.as_array()) {
                for entry in channel_list {
                    let Some(channel_name) = entry.as_str() else {
                        continue;
                    };
                    if let Some(spec) = channels.get(channel_name) {
                        mode_channels.push(spec.clone());
                    } else {
                        let function = guess_function_from_name(channel_name);
                        mode_channels.push(ChannelSpec {
                            name: channel_name.to_owned(),
                            function,
                            open_value: matches!(function, ChannelFunction::Shutter).then_some(255),
                            strobe_range: None,
                        });
                    }
                }
            }
            if !mode_channels.is_empty() {
                modes.push(FixtureMode {
                    name: mode_name,
                    channels: mode_channels,
                });
            }
        }
    }
    if modes.is_empty() {
        return Err("OFL: el fixture no tiene modos con canales".to_owned());
    }

    let slug = path.trim_end_matches(".json").replace('/', ":");
    Ok(FixtureProfile {
        id: format!("ofl:{slug}"),
        manufacturer,
        name: name.to_owned(),
        category,
        modes,
        source: format!("Open Fixture Library · {path}"),
    })
}

// ---------------------------------------------------------------------------
// Pads de la consola
// ---------------------------------------------------------------------------

/// Definición visible de un pad de la consola LightShow.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PadInfo {
    /// Identificador que entiende el motor.
    pub id: String,
    /// Etiqueta visible.
    pub label: String,
    /// Grupo visual (`movimiento`, `color`, `efecto`).
    pub group: String,
    /// Color sugerido en formato CSS cuando aplica.
    #[serde(default)]
    pub color: Option<String>,
    /// `true` si el pad fue creado por el usuario y guardado en el launchpad.
    #[serde(default)]
    pub custom: bool,
}

/// Movimiento personalizado creado desde el constructor y guardado en el launchpad.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CustomMovement {
    /// Identificador (`custom.mov...`).
    pub id: String,
    /// Nombre visible.
    pub label: String,
    /// Forma: circle, oval, square, triangle, diamond, infinity, side_by_side, zigzag.
    pub shape: String,
    /// Amplitud horizontal 0..1.
    #[serde(default = "default_shape_size")]
    pub width: f32,
    /// Amplitud vertical 0..1.
    #[serde(default = "default_shape_size")]
    pub height: f32,
    /// Velocidad relativa.
    #[serde(default = "one")]
    pub speed: f32,
    /// Desfase entre fixtures 0..1 (0 = todos juntos, 1 = un ciclo completo).
    #[serde(default)]
    pub phase_spread: f32,
    /// Invertir sentido.
    #[serde(default)]
    pub reverse: bool,
    /// Espejar fixtures alternos.
    #[serde(default)]
    pub mirror: bool,
}

fn default_shape_size() -> f32 {
    0.8
}

/// Efecto/color personalizado creado desde el constructor y guardado en el launchpad.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CustomEffect {
    /// Identificador (`custom.fx...`).
    pub id: String,
    /// Nombre visible.
    pub label: String,
    /// Colores en formato `#rrggbb` (1 a 4).
    #[serde(default)]
    pub colors: Vec<String>,
    /// Modo de color: solid, steps, fade, rainbow.
    #[serde(default = "default_color_mode")]
    pub color_mode: String,
    /// Modo de intensidad: solid, pulse, breathe, blink, strobe.
    #[serde(default = "default_dimmer_mode")]
    pub dimmer_mode: String,
    /// Velocidad relativa.
    #[serde(default = "one")]
    pub speed: f32,
    /// Desfase por fixture 0..1.
    #[serde(default)]
    pub spread: f32,
    /// Profundidad de pulso/parpadeo 0..1.
    #[serde(default = "default_shape_size")]
    pub depth: f32,
}

fn default_color_mode() -> String {
    "solid".to_owned()
}

fn default_dimmer_mode() -> String {
    "solid".to_owned()
}

const CUSTOM_MOVEMENT_SHAPES: [&str; 8] = [
    "circle",
    "oval",
    "square",
    "triangle",
    "diamond",
    "infinity",
    "side_by_side",
    "zigzag",
];

const CUSTOM_COLOR_MODES: [&str; 4] = ["solid", "steps", "fade", "rainbow"];
const CUSTOM_DIMMER_MODES: [&str; 5] = ["solid", "pulse", "breathe", "blink", "strobe"];

/// Pads de movimiento disponibles.
#[must_use]
pub fn movement_pads() -> Vec<PadInfo> {
    let entries = [
        ("mov.center", "Centro"),
        ("mov.left", "Izquierda"),
        ("mov.right", "Derecha"),
        ("mov.up", "Arriba"),
        ("mov.down", "Abajo"),
        ("mov.circle", "Círculo"),
        ("mov.figure8", "Figura 8"),
        ("mov.sweep", "Barrido"),
        ("mov.tilt_wave", "Onda"),
        ("mov.spiral", "Espiral"),
        ("mov.bounce", "Rebote"),
        // Presets más usados en fiestas, clubes y escenarios
        ("mov.ballyhoo", "Ballyhoo Fiesta"),
        ("mov.fan_out", "Abanico (Fan)"),
        ("mov.fan_breath", "Abanico Dinámico"),
        ("mov.tilt_drop", "Tilt Drop"),
        ("mov.flyout", "Flyout Escenario"),
        ("mov.cross_x", "Cruce en X"),
        ("mov.crowd_scan", "Escaneo Pista"),
        // Presets Chauvet DJ (Totem Mode e ILS)
        ("mov.chauvet_totem", "Chauvet Totem Pista"),
        ("mov.chauvet_ils_sync", "Chauvet ILS Sync"),
    ];
    entries
        .into_iter()
        .map(|(id, label)| PadInfo {
            id: id.to_owned(),
            label: label.to_owned(),
            group: "movimiento".to_owned(),
            color: None,
            custom: false,
        })
        .collect()
}

const COLOR_PADS: [(&str, &str, u8, u8, u8, u8, u8); 8] = [
    ("fx.white", "Blanco", 0, 0, 0, 255, 0),
    ("fx.red", "Rojo", 255, 0, 0, 0, 32),
    ("fx.orange", "Naranja", 255, 128, 0, 0, 64),
    ("fx.yellow", "Amarillo", 255, 255, 0, 0, 96),
    ("fx.green", "Verde", 0, 255, 0, 0, 128),
    ("fx.cyan", "Cian", 0, 255, 255, 0, 160),
    ("fx.blue", "Azul", 0, 0, 255, 0, 192),
    ("fx.magenta", "Magenta", 255, 0, 255, 0, 224),
];

/// Pads de color y efecto disponibles.
#[must_use]
pub fn effect_pads() -> Vec<PadInfo> {
    let mut pads = Vec::new();
    for (id, label, r, g, b, w, _) in COLOR_PADS {
        let hex = if w > 0 && r == 0 && g == 0 && b == 0 {
            "#ffffff".to_owned()
        } else {
            format!("#{r:02x}{g:02x}{b:02x}")
        };
        pads.push(PadInfo {
            id: id.to_owned(),
            label: label.to_owned(),
            group: "color".to_owned(),
            color: Some(hex),
            custom: false,
        });
    }
    for (id, label) in [
        ("fx.strobe", "Strobe"),
        ("fx.pulse", "Pulso"),
        ("fx.rainbow", "Arcoíris"),
        ("fx.chase", "Chase"),
        // Presets más usados en fiestas y discotecas
        ("fx.police", "Policía Rojo/Azul"),
        ("fx.fire_club", "Fuego Club"),
        ("fx.cyber_bump", "Bump Cian/Magenta"),
        ("fx.dimmer_wave", "Onda Dimmer"),
        ("fx.blinder_hit", "Blinder Golpe"),
        ("fx.random_spark", "Chispa Aleatoria"),
        ("fx.uv_rave", "Rave UV / Neón"),
        ("fx.strobe_color", "Strobe Color"),
        // Presets Chauvet ILS (Instant Light Shows)
        ("fx.chauvet_ils_party", "Chauvet ILS Fiesta"),
        ("fx.chauvet_ils_warm", "Chauvet ILS Ámbar"),
        ("fx.chauvet_ils_uv", "Chauvet ILS UV+Strobe"),
    ] {
        pads.push(PadInfo {
            id: id.to_owned(),
            label: label.to_owned(),
            group: "efecto".to_owned(),
            color: None,
            custom: false,
        });
    }
    pads
}

fn is_valid_movement_pad(id: &str) -> bool {
    movement_pads().iter().any(|pad| pad.id == id)
}

fn is_valid_effect_pad(id: &str) -> bool {
    effect_pads().iter().any(|pad| pad.id == id)
}

/// Etiqueta de un pad de movimiento personalizado.
fn custom_movement_pad(custom: &CustomMovement) -> PadInfo {
    PadInfo {
        id: custom.id.clone(),
        label: custom.label.clone(),
        group: "movimiento".to_owned(),
        color: None,
        custom: true,
    }
}

/// Etiqueta de un pad de efecto personalizado.
fn custom_effect_pad(custom: &CustomEffect) -> PadInfo {
    PadInfo {
        id: custom.id.clone(),
        label: custom.label.clone(),
        group: "efecto".to_owned(),
        color: custom.colors.first().cloned(),
        custom: true,
    }
}

// ---------------------------------------------------------------------------
// Documento de show
// ---------------------------------------------------------------------------

/// Universo DMX configurado en LightShow.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct UniverseConfig {
    /// Identificador interno.
    pub id: String,
    /// Nombre visible.
    pub name: String,
    /// Número de universo Art-Net (0..32767).
    pub artnet_universe: u16,
    /// Destino IP o IP:puerto (para Art-Net).
    #[serde(default)]
    pub target: String,
    /// Transporte de salida: `artnet`, `usb_chauvet`, `usb_enttec_pro` o `usb_open_dmx`.
    #[serde(default = "default_transport")]
    pub transport: String,
    /// Puerto USB/serie (`COM3`, `/dev/ttyUSB0`, `/dev/cu.usbserial-...`) cuando usa USB DMX.
    #[serde(default)]
    pub usb_port: String,
    /// Enviar este universo por red o USB.
    #[serde(default = "yes")]
    pub enabled: bool,
}

fn default_transport() -> String {
    "artnet".to_owned()
}

fn yes() -> bool {
    true
}

fn one() -> f32 {
    1.0
}

fn default_movement_pad() -> String {
    "mov.center".to_owned()
}

fn default_effect_pad() -> String {
    "fx.white".to_owned()
}

/// Fixture parcheado en un universo y dirección DMX.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PatchedFixture {
    /// Identificador interno.
    pub id: String,
    /// Nombre visible en la consola.
    pub name: String,
    /// Perfil de fixture utilizado.
    pub profile_id: String,
    /// Índice del modo dentro del perfil.
    #[serde(default)]
    pub mode_index: usize,
    /// Universo al que pertenece.
    pub universe_id: String,
    /// Dirección DMX inicial (1..512).
    pub address: u16,
    /// Grupo visible para selección rápida.
    #[serde(default)]
    pub group: String,
    /// Pad de movimiento activo para este fixture.
    #[serde(default = "default_movement_pad")]
    pub movement: String,
    /// Pad de efecto/color base activo para este fixture.
    #[serde(default = "default_effect_pad")]
    pub effect: String,
    /// Invertir pan.
    #[serde(default)]
    pub invert_pan: bool,
    /// Invertir tilt.
    #[serde(default)]
    pub invert_tilt: bool,
    /// Nivel propio del fixture 0..1.
    #[serde(default = "one")]
    pub level: f32,
}

/// Documento completo de un show de luces LightShow.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LightShow {
    /// Versión del esquema.
    #[serde(default = "default_schema")]
    pub schema_version: u32,
    /// Nombre del show.
    #[serde(default = "default_show_name")]
    pub name: String,
    /// Universos configurados.
    #[serde(default = "default_universes")]
    pub universes: Vec<UniverseConfig>,
    /// Fixtures parcheados.
    #[serde(default)]
    pub fixtures: Vec<PatchedFixture>,
    /// Perfiles creados por el usuario o importados de OFL.
    #[serde(default)]
    pub custom_profiles: Vec<FixtureProfile>,
    /// Movimientos personalizados guardados en el launchpad.
    #[serde(default)]
    pub custom_movements: Vec<CustomMovement>,
    /// Efectos/colores personalizados guardados en el launchpad.
    #[serde(default)]
    pub custom_effects: Vec<CustomEffect>,
    /// Ids de fixtures seleccionados en la consola.
    #[serde(default)]
    pub selected_fixture_ids: Vec<String>,
    /// Modo "Mezclar efectos": los pads de efecto se comportan como override temporal.
    #[serde(default)]
    pub mix_mode: bool,
    /// Pad de efecto/color temporal superpuesto (no debería persistir tras reiniciar).
    #[serde(default)]
    pub override_effect: Option<String>,
    /// Fixtures alcanzados por la capa temporal.
    #[serde(default)]
    pub override_targets: Vec<String>,
    /// Máster general 0..1.
    #[serde(default = "one")]
    pub master: f32,
    /// BPM para efectos sincronizados.
    #[serde(default = "default_bpm")]
    pub bpm: f32,
    /// Amplitud de movimientos 0..1.5.
    #[serde(default = "one")]
    pub movement_size: f32,
    /// Velocidad de movimientos (multiplicador).
    #[serde(default = "one")]
    pub movement_speed: f32,
    /// Velocidad de efectos (multiplicador).
    #[serde(default = "one")]
    pub effect_speed: f32,
    /// Habilitar salida Art-Net.
    #[serde(default)]
    pub output_enabled: bool,
    /// Apagón general (emite ceros).
    #[serde(default)]
    pub blackout: bool,
}

fn default_schema() -> u32 {
    SHOW_SCHEMA_VERSION
}

fn default_show_name() -> String {
    "LightShow".to_owned()
}

fn default_bpm() -> f32 {
    120.0
}

fn default_universes() -> Vec<UniverseConfig> {
    vec![UniverseConfig {
        id: "u1".to_owned(),
        name: "Universo 1".to_owned(),
        artnet_universe: 0,
        target: "127.0.0.1".to_owned(),
        transport: default_transport(),
        usb_port: String::new(),
        enabled: true,
    }]
}

impl Default for LightShow {
    fn default() -> Self {
        Self {
            schema_version: SHOW_SCHEMA_VERSION,
            name: default_show_name(),
            universes: default_universes(),
            fixtures: Vec::new(),
            custom_profiles: Vec::new(),
            custom_movements: Vec::new(),
            custom_effects: Vec::new(),
            selected_fixture_ids: Vec::new(),
            mix_mode: false,
            override_effect: None,
            override_targets: Vec::new(),
            master: 1.0,
            bpm: default_bpm(),
            movement_size: 1.0,
            movement_speed: 1.0,
            effect_speed: 1.0,
            output_enabled: false,
            blackout: false,
        }
    }
}

impl LightShow {
    /// Limpia el estado temporal de mezcla (al cargar un show guardado).
    pub fn clear_runtime(&mut self) {
        self.override_effect = None;
        self.override_targets.clear();
    }

    fn profile_for<'a>(
        &'a self,
        builtins: &'a [FixtureProfile],
        id: &str,
    ) -> Option<&'a FixtureProfile> {
        self.custom_profiles
            .iter()
            .find(|profile| profile.id == id)
            .or_else(|| builtins.iter().find(|profile| profile.id == id))
    }

    /// Valida universos, referencias de perfil y direcciones DMX.
    pub fn validate(&self, builtins: &[FixtureProfile]) -> Result<(), String> {
        if self.universes.is_empty() {
            return Err("Debe existir al menos un universo DMX".to_owned());
        }
        let mut universe_ids = HashSet::new();
        for universe in &self.universes {
            if universe.id.trim().is_empty() {
                return Err("Hay un universo sin identificador".to_owned());
            }
            if !universe_ids.insert(universe.id.as_str()) {
                return Err(format!("Universo duplicado: {}", universe.name));
            }
            let is_usb = UsbDmxProtocol::from_transport(&universe.transport).is_some();
            if !is_usb {
                if universe.artnet_universe > 0x7FFF {
                    return Err(format!(
                        "El universo Art-Net de «{}» debe estar entre 0 y 32767",
                        universe.name
                    ));
                }
                let target = universe.target.trim();
                if target.is_empty() {
                    return Err(format!(
                        "El universo «{}» no tiene dirección de destino",
                        universe.name
                    ));
                }
            }
        }
        let mut fixture_ids = HashSet::new();
        for fixture in &self.fixtures {
            if fixture.id.trim().is_empty() || !fixture_ids.insert(fixture.id.as_str()) {
                return Err(format!("Fixture duplicado o sin id: {}", fixture.name));
            }
            if !universe_ids.contains(fixture.universe_id.as_str()) {
                return Err(format!(
                    "El fixture «{}» apunta a un universo inexistente",
                    fixture.name
                ));
            }
            let profile = self
                .profile_for(builtins, &fixture.profile_id)
                .ok_or_else(|| format!("Perfil no encontrado para «{}»", fixture.name))?;
            let mode = profile
                .mode(fixture.mode_index)
                .ok_or_else(|| format!("El perfil de «{}» no tiene modos", fixture.name))?;
            if mode.channels.is_empty() {
                return Err(format!("El modo de «{}» no tiene canales", fixture.name));
            }
            let channels = mode.channels.len();
            let end = usize::from(fixture.address) + channels - 1;
            if fixture.address == 0 || end > UNIVERSE_CHANNELS {
                return Err(format!(
                    "El fixture «{}» ocupa los canales {}-{}, fuera del universo de 512",
                    fixture.name, fixture.address, end
                ));
            }
        }
        let mut movement_ids = HashSet::new();
        for custom in &self.custom_movements {
            if custom.id.trim().is_empty() || custom.label.trim().is_empty() {
                return Err("Hay un movimiento personalizado sin id o nombre".to_owned());
            }
            if !movement_ids.insert(custom.id.as_str()) {
                return Err(format!("Movimiento personalizado duplicado: {}", custom.id));
            }
            if !CUSTOM_MOVEMENT_SHAPES.contains(&custom.shape.as_str()) {
                return Err(format!(
                    "Forma desconocida en el movimiento «{}»: {}",
                    custom.label, custom.shape
                ));
            }
        }
        let mut effect_ids = HashSet::new();
        for custom in &self.custom_effects {
            if custom.id.trim().is_empty() || custom.label.trim().is_empty() {
                return Err("Hay un efecto personalizado sin id o nombre".to_owned());
            }
            if !effect_ids.insert(custom.id.as_str()) {
                return Err(format!("Efecto personalizado duplicado: {}", custom.id));
            }
            if !CUSTOM_COLOR_MODES.contains(&custom.color_mode.as_str()) {
                return Err(format!(
                    "Modo de color desconocido en el efecto «{}»: {}",
                    custom.label, custom.color_mode
                ));
            }
            if !CUSTOM_DIMMER_MODES.contains(&custom.dimmer_mode.as_str()) {
                return Err(format!(
                    "Modo de intensidad desconocido en el efecto «{}»: {}",
                    custom.label, custom.dimmer_mode
                ));
            }
            if custom.colors.len() > 8 {
                return Err(format!(
                    "El efecto «{}» admite como máximo 8 colores",
                    custom.label
                ));
            }
        }
        Ok(())
    }

    /// Busca un movimiento personalizado por id.
    #[must_use]
    pub fn custom_movement(&self, id: &str) -> Option<&CustomMovement> {
        self.custom_movements.iter().find(|item| item.id == id)
    }

    /// Busca un efecto personalizado por id.
    #[must_use]
    pub fn custom_effect(&self, id: &str) -> Option<&CustomEffect> {
        self.custom_effects.iter().find(|item| item.id == id)
    }
}

/// Estado de salida de un universo para mostrar en la consola.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UniverseStatus {
    /// Id del universo.
    pub id: String,
    /// Nombre visible.
    pub name: String,
    /// Universo Art-Net.
    pub artnet_universe: u16,
    /// Destino IP configurado.
    pub target: String,
    /// Transporte de salida (`artnet`, `usb_chauvet`, `usb_enttec_pro`, `usb_open_dmx`).
    pub transport: String,
    /// Puerto USB/serie configurado.
    pub usb_port: String,
    /// Habilitado.
    pub enabled: bool,
    /// Paquetes DMX enviados.
    pub sent: u64,
    /// Último error de envío.
    pub error: Option<String>,
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> (u8, u8, u8) {
    let h = h.rem_euclid(1.0);
    let i = (h * 6.0).floor();
    let f = h * 6.0 - i;
    let p = v * (1.0 - s);
    let q = v * (1.0 - f * s);
    let t = v * (1.0 - (1.0 - f) * s);
    let (r, g, b) = match i as i32 % 6 {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    (
        (r.clamp(0.0, 1.0) * 255.0).round() as u8,
        (g.clamp(0.0, 1.0) * 255.0).round() as u8,
        (b.clamp(0.0, 1.0) * 255.0).round() as u8,
    )
}

fn color_pad_value(id: &str) -> Option<(u8, u8, u8, u8, u8)> {
    COLOR_PADS
        .iter()
        .find(|(pad_id, ..)| *pad_id == id)
        .map(|&(_, _, r, g, b, w, wheel)| (r, g, b, w, wheel))
}

#[derive(Clone, Copy)]
struct Look {
    r: u8,
    g: u8,
    b: u8,
    w: u8,
    wheel: u8,
    dimmer: f32,
    strobe: f32,
}

fn base_effect(id: &str, t: f32, speed: f32, bpm: f32, phase: f32) -> Look {
    if let Some((r, g, b, w, wheel)) = color_pad_value(id) {
        return Look {
            r,
            g,
            b,
            w,
            wheel,
            dimmer: 1.0,
            strobe: 0.0,
        };
    }
    match id {
        "fx.rainbow" => {
            let hue = (t * speed * 0.14 + phase * 0.05).rem_euclid(1.0);
            let (r, g, b) = hsv_to_rgb(hue, 1.0, 1.0);
            Look {
                r,
                g,
                b,
                w: 0,
                wheel: (hue * 224.0).round().clamp(0.0, 255.0) as u8,
                dimmer: 1.0,
                strobe: 0.0,
            }
        }
        "fx.chase" => {
            let index = ((t * speed * 2.2 + phase).floor() as i64).rem_euclid(7) + 1;
            let (_, _, r, g, b, w, wheel) = COLOR_PADS[index as usize % COLOR_PADS.len()];
            Look {
                r,
                g,
                b,
                w,
                wheel,
                dimmer: 1.0,
                strobe: 0.0,
            }
        }
        "fx.pulse" => {
            let beat = (t * (bpm.max(40.0) / 60.0) * speed).rem_euclid(1.0);
            let pulse = 0.12 + 0.88 * (0.5 + 0.5 * (beat * TAU).sin());
            Look {
                r: 0,
                g: 0,
                b: 0,
                w: 255,
                wheel: 0,
                dimmer: pulse,
                strobe: 0.0,
            }
        }
        "fx.strobe" => Look {
            r: 0,
            g: 0,
            b: 0,
            w: 255,
            wheel: 0,
            dimmer: 1.0,
            strobe: 1.0,
        },
        "fx.police" => {
            let beat = (t * (bpm.max(40.0) / 60.0) * speed * 2.0 + phase * 2.0).rem_euclid(2.0);
            let is_red = beat < 1.0;
            let flash = if beat.fract() < 0.45 || (beat.fract() > 0.55 && beat.fract() < 0.85) {
                1.0
            } else {
                0.08
            };
            if is_red {
                Look {
                    r: 255,
                    g: 0,
                    b: 0,
                    w: 0,
                    wheel: 32,
                    dimmer: flash,
                    strobe: 0.0,
                }
            } else {
                Look {
                    r: 0,
                    g: 40,
                    b: 255,
                    w: 0,
                    wheel: 192,
                    dimmer: flash,
                    strobe: 0.0,
                }
            }
        }
        "fx.fire_club" => {
            let wave = 0.5 + 0.5 * (t * speed * 5.2 + phase * TAU * 1.7).sin();
            let flicker = 0.55 + 0.45 * (t * speed * 11.3 + phase * 7.0).sin().abs();
            let g = (wave * 155.0).round() as u8;
            Look {
                r: 255,
                g,
                b: 0,
                w: 0,
                wheel: 64,
                dimmer: flicker,
                strobe: 0.0,
            }
        }
        "fx.cyber_bump" => {
            let step =
                ((t * (bpm.max(40.0) / 60.0) * speed + phase * 0.5).floor() as i64).rem_euclid(2);
            if step == 0 {
                Look {
                    r: 0,
                    g: 245,
                    b: 255,
                    w: 0,
                    wheel: 160,
                    dimmer: 1.0,
                    strobe: 0.0,
                }
            } else {
                Look {
                    r: 255,
                    g: 0,
                    b: 190,
                    w: 0,
                    wheel: 224,
                    dimmer: 1.0,
                    strobe: 0.0,
                }
            }
        }
        "fx.dimmer_wave" => {
            let wave =
                0.5 + 0.5 * (t * (bpm.max(40.0) / 60.0) * speed * TAU * 0.5 - phase * TAU).sin();
            let hue = (t * 0.04 + phase * 0.1).rem_euclid(1.0);
            let (r, g, b) = hsv_to_rgb(hue, 0.85, 1.0);
            Look {
                r,
                g,
                b,
                w: 0,
                wheel: (hue * 224.0).round().clamp(0.0, 255.0) as u8,
                dimmer: 0.05 + 0.95 * wave * wave,
                strobe: 0.0,
            }
        }
        "fx.blinder_hit" => {
            let beat = (t * (bpm.max(40.0) / 60.0) * speed * 0.5).rem_euclid(1.0);
            let decay = (1.0 - beat).powf(2.2).clamp(0.08, 1.0);
            Look {
                r: 255,
                g: 205,
                b: 130,
                w: 255,
                wheel: 0,
                dimmer: decay,
                strobe: 0.0,
            }
        }
        "fx.random_spark" => {
            let tick = (t * speed * 9.0 + phase * 13.7).floor();
            let hash = ((tick * 12.9898 + phase * 78.233).sin() * 43_758.547)
                .fract()
                .abs();
            let lit = if hash > 0.68 { 1.0 } else { 0.06 };
            Look {
                r: 210,
                g: 235,
                b: 255,
                w: 255,
                wheel: 0,
                dimmer: lit,
                strobe: 0.0,
            }
        }
        "fx.uv_rave" => {
            let beat = (t * (bpm.max(40.0) / 60.0) * speed * 0.5 + phase * 0.3).rem_euclid(1.0);
            let (r, g, b, wheel) = if beat < 0.33 {
                (140, 0, 255, 210)
            } else if beat < 0.66 {
                (255, 0, 175, 224)
            } else {
                (0, 255, 210, 160)
            };
            let dim = 0.35 + 0.65 * (0.5 + 0.5 * (beat * TAU * 2.0).sin());
            Look {
                r,
                g,
                b,
                w: 0,
                wheel,
                dimmer: dim,
                strobe: 0.0,
            }
        }
        "fx.chauvet_ils_party" => {
            let beat = (t * (bpm.max(40.0) / 60.0) * speed + phase * 0.5).rem_euclid(4.0);
            let (r, g, b, wheel) = match beat.floor() as i32 {
                0 => (255, 40, 0, 32),
                1 => (0, 220, 255, 160),
                2 => (255, 0, 210, 224),
                _ => (60, 255, 60, 128),
            };
            let dim = 0.55 + 0.45 * (1.0 - beat.fract()).powf(1.5);
            Look {
                r,
                g,
                b,
                w: 0,
                wheel,
                dimmer: dim,
                strobe: 0.0,
            }
        }
        "fx.chauvet_ils_warm" => {
            let wave = 0.65 + 0.35 * (t * speed * 1.4 + phase * 2.0).sin();
            Look {
                r: 255,
                g: 145,
                b: 25,
                w: 140,
                wheel: 64,
                dimmer: wave.clamp(0.2, 1.0),
                strobe: 0.0,
            }
        }
        "fx.chauvet_ils_uv" => {
            let beat = (t * (bpm.max(40.0) / 60.0) * speed * 2.0).rem_euclid(4.0);
            let hit = beat < 0.28;
            Look {
                r: if hit { 255 } else { 110 },
                g: if hit { 255 } else { 0 },
                b: 255,
                w: if hit { 255 } else { 0 },
                wheel: 210,
                dimmer: 1.0,
                strobe: if hit { 0.85 } else { 0.0 },
            }
        }
        "fx.strobe_color" => {
            let hue = (t * speed * 0.45 + phase * 0.25).rem_euclid(1.0);
            let (r, g, b) = hsv_to_rgb(hue, 1.0, 1.0);
            Look {
                r,
                g,
                b,
                w: 0,
                wheel: (hue * 224.0).round().clamp(0.0, 255.0) as u8,
                dimmer: 1.0,
                strobe: 1.0,
            }
        }
        _ => Look {
            r: 0,
            g: 0,
            b: 0,
            w: 255,
            wheel: 0,
            dimmer: 1.0,
            strobe: 0.0,
        },
    }
}

fn apply_override(
    mut base: Look,
    override_id: &str,
    t: f32,
    speed: f32,
    bpm: f32,
    phase: f32,
) -> Look {
    if let Some((r, g, b, w, wheel)) = color_pad_value(override_id) {
        base.r = r;
        base.g = g;
        base.b = b;
        base.w = w;
        base.wheel = wheel;
        return base;
    }
    match override_id {
        "fx.strobe" => {
            base.dimmer = base.dimmer.max(0.85);
            base.strobe = 1.0;
        }
        "fx.pulse" => {
            let beat = (t * (bpm.max(40.0) / 60.0) * speed).rem_euclid(1.0);
            base.dimmer = 0.12 + 0.88 * (0.5 + 0.5 * (beat * TAU).sin());
        }
        "fx.rainbow" => {
            let hue = (t * speed * 0.14 + phase * 0.05).rem_euclid(1.0);
            let (r, g, b) = hsv_to_rgb(hue, 1.0, 1.0);
            base.r = r;
            base.g = g;
            base.b = b;
            base.w = 0;
            base.wheel = (hue * 224.0).round().clamp(0.0, 255.0) as u8;
        }
        "fx.chase" => {
            let index = ((t * speed * 2.2 + phase).floor() as i64).rem_euclid(7) + 1;
            let (_, _, r, g, b, w, wheel) = COLOR_PADS[index as usize % COLOR_PADS.len()];
            base.r = r;
            base.g = g;
            base.b = b;
            base.w = w;
            base.wheel = wheel;
        }
        _ => {
            base = base_effect(override_id, t, speed, bpm, phase);
        }
    }
    base
}

fn triangle(phase: f32) -> f32 {
    let x = phase.rem_euclid(1.0);
    if x < 0.5 { x * 2.0 } else { 2.0 - x * 2.0 }
}

fn poly_path(points: &[(f32, f32)], u: f32) -> (f32, f32) {
    let u = u.rem_euclid(1.0);
    let pos = u * points.len() as f32;
    let index = (pos.floor() as usize) % points.len();
    let fraction = pos.fract();
    let (x0, y0) = points[index];
    let (x1, y1) = points[(index + 1) % points.len()];
    (x0 + (x1 - x0) * fraction, y0 + (y1 - y0) * fraction)
}

fn custom_movement_pose(
    custom: &CustomMovement,
    fixture_index: usize,
    fixture_count: usize,
    t: f32,
    global_speed: f32,
    size_scale: f32,
) -> (f32, f32) {
    let speed = custom.speed.clamp(0.05, 6.0) * global_speed.clamp(0.05, 6.0);
    let size = size_scale.clamp(0.0, 1.5);
    let amp_x = (custom.width.clamp(0.0, 1.0) * 0.46 * size).min(0.49);
    let amp_y = (custom.height.clamp(0.0, 1.0) * 0.46 * size).min(0.49);
    let direction = if custom.reverse { -1.0 } else { 1.0 };
    let phase = if fixture_count > 1 {
        fixture_index as f32 / (fixture_count - 1) as f32 * custom.phase_spread.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let theta = TAU * speed * 0.28 * t * direction + phase * TAU;
    let side = if fixture_index % 2 == 0 { -1.0 } else { 1.0 };
    let (mut dx, dy) = match custom.shape.as_str() {
        "circle" | "oval" => (amp_x * theta.cos(), amp_y * theta.sin()),
        "square" => {
            let (x, y) = poly_path(
                &[(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)],
                theta / TAU,
            );
            (x * amp_x, y * amp_y)
        }
        "diamond" => {
            let (x, y) = poly_path(
                &[(0.0, -1.0), (1.0, 0.0), (0.0, 1.0), (-1.0, 0.0)],
                theta / TAU,
            );
            (x * amp_x, y * amp_y)
        }
        "triangle" => {
            let (x, y) = poly_path(&[(0.0, -1.0), (1.0, 1.0), (-1.0, 1.0)], theta / TAU);
            (x * amp_x, y * amp_y)
        }
        "infinity" => (amp_x * theta.sin(), amp_y * (2.0 * theta).sin() * 0.75),
        "side_by_side" => (
            amp_x * (side * 0.35 + 0.5 * theta.sin()),
            amp_y * (0.5 + 0.5 * theta.sin()).mul_add(2.0, -1.0) * 0.35,
        ),
        "zigzag" => (
            amp_x * (triangle(theta / TAU) * 2.0 - 1.0),
            amp_y
                * if ((theta / TAU) * 2.0).floor() as i64 % 2 == 0 {
                    -0.5
                } else {
                    0.5
                },
        ),
        _ => (0.0, 0.0),
    };
    if custom.mirror && fixture_index % 2 == 1 {
        dx = -dx;
    }
    ((0.5 + dx).clamp(0.01, 0.99), (0.5 + dy).clamp(0.01, 0.99))
}

fn parse_hex_color(value: &str) -> Option<(u8, u8, u8)> {
    let hex = value.trim().trim_start_matches('#');
    if hex.len() == 3 {
        let r = u8::from_str_radix(&hex[0..1], 16).ok()? * 17;
        let g = u8::from_str_radix(&hex[1..2], 16).ok()? * 17;
        let b = u8::from_str_radix(&hex[2..3], 16).ok()? * 17;
        Some((r, g, b))
    } else if hex.len() == 6 {
        let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
        let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
        let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
        Some((r, g, b))
    } else {
        None
    }
}

fn rgb_hue(r: u8, g: u8, b: u8) -> f32 {
    let (r, g, b) = (
        f32::from(r) / 255.0,
        f32::from(g) / 255.0,
        f32::from(b) / 255.0,
    );
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    if delta <= 0.0001 {
        return 0.0;
    }
    let hue = if (max - r).abs() < 0.0001 {
        ((g - b) / delta) % 6.0
    } else if (max - g).abs() < 0.0001 {
        (b - r) / delta + 2.0
    } else {
        (r - g) / delta + 4.0
    };
    (hue / 6.0).rem_euclid(1.0)
}

fn color_look_from_rgb(r: u8, g: u8, b: u8) -> (u8, u8, u8, u8, u8) {
    if r >= 245 && g >= 245 && b >= 245 {
        (0, 0, 0, 255, 0)
    } else {
        let wheel = (rgb_hue(r, g, b) * 224.0).round().clamp(0.0, 255.0) as u8;
        (r, g, b, 0, wheel)
    }
}

fn custom_effect_look(
    custom: &CustomEffect,
    fixture_index: usize,
    fixture_count: usize,
    t: f32,
    global_speed: f32,
) -> Look {
    let speed = custom.speed.clamp(0.05, 6.0) * global_speed.clamp(0.05, 6.0);
    let phase = if fixture_count > 1 {
        fixture_index as f32 / (fixture_count - 1) as f32 * custom.spread.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let parsed: Vec<(u8, u8, u8)> = custom
        .colors
        .iter()
        .filter_map(|value| parse_hex_color(value))
        .collect();
    let colors = if parsed.is_empty() {
        vec![(255, 255, 255)]
    } else {
        parsed
    };
    let (r, g, b, w, wheel) = match custom.color_mode.as_str() {
        "rainbow" => {
            let hue = (t * speed * 0.14 + phase).rem_euclid(1.0);
            let (r, g, b) = hsv_to_rgb(hue, 1.0, 1.0);
            (r, g, b, 0, (hue * 224.0).round() as u8)
        }
        "steps" => {
            let index =
                ((t * speed * 0.9 + phase).floor() as i64).rem_euclid(colors.len() as i64) as usize;
            let (r, g, b) = colors[index];
            color_look_from_rgb(r, g, b)
        }
        "fade" => {
            let position = (t * speed * 0.45 + phase).rem_euclid(1.0) * colors.len() as f32;
            let index = (position.floor() as usize) % colors.len();
            let fraction = position.fract();
            let (ar, ag, ab) = colors[index];
            let (br, bg, bb) = colors[(index + 1) % colors.len()];
            let mix = |a: u8, b: u8| -> u8 {
                (f32::from(a) + (f32::from(b) - f32::from(a)) * fraction)
                    .round()
                    .clamp(0.0, 255.0) as u8
            };
            let (r, g, b) = (mix(ar, br), mix(ag, bg), mix(ab, bb));
            color_look_from_rgb(r, g, b)
        }
        _ => {
            let (r, g, b) = colors[0];
            color_look_from_rgb(r, g, b)
        }
    };
    let depth = custom.depth.clamp(0.0, 1.0);
    let phase_t = (t * speed + phase * 0.5).rem_euclid(1.0);
    let (dimmer, strobe) = match custom.dimmer_mode.as_str() {
        "pulse" => (
            1.0 - depth + depth * (0.5 + 0.5 * (TAU * phase_t).sin()),
            0.0,
        ),
        "breathe" => (
            1.0 - depth + depth * (0.5 - 0.5 * (TAU * phase_t).cos()),
            0.0,
        ),
        "blink" => (if phase_t < 0.5 { 1.0 } else { 1.0 - depth }, 0.0),
        "strobe" => (1.0, 1.0),
        _ => (1.0, 0.0),
    };
    Look {
        r,
        g,
        b,
        w,
        wheel,
        dimmer,
        strobe,
    }
}

fn movement_pose(id: &str, t: f32, speed: f32, size: f32, phase: f32) -> (f32, f32) {
    let speed = speed.clamp(0.05, 6.0);
    let amp = (size.clamp(0.0, 1.5) * 0.42).min(0.48);
    let theta = TAU * speed * 0.28 * t + phase * TAU;
    let (pan, tilt) = match id {
        "mov.center" => (0.5, 0.5),
        "mov.left" => (0.15, 0.5),
        "mov.right" => (0.85, 0.5),
        "mov.up" => (0.5, 0.15),
        "mov.down" => (0.5, 0.85),
        "mov.circle" => (0.5 + amp * theta.cos(), 0.5 + amp * theta.sin()),
        "mov.figure8" => (
            0.5 + amp * theta.sin(),
            0.5 + amp * (2.0 * theta).sin() * 0.72,
        ),
        "mov.sweep" => (0.5 + amp * theta.sin(), 0.5),
        "mov.tilt_wave" => (0.5, 0.5 + amp * theta.sin()),
        "mov.spiral" => {
            let radius = amp * (0.32 + 0.68 * (0.5 + 0.5 * (theta * 0.5).sin()));
            (0.5 + radius * theta.cos(), 0.5 + radius * theta.sin())
        }
        "mov.bounce" => (0.5, 0.5 + amp * (triangle(theta / TAU) * 2.0 - 1.0)),
        "mov.ballyhoo" => {
            // Movimiento caótico armónico clásico de fiesta con desfase por fixture
            let p1 = (theta * 1.13 + phase * 4.3).sin();
            let p2 = (theta * 0.67 + phase * 2.1).cos();
            let t1 = (theta * 1.47 + phase * 5.7).cos();
            let t2 = (theta * 0.83 + phase * 3.1).sin();
            (
                0.5 + amp * (0.65 * p1 + 0.35 * p2),
                0.5 + amp * (0.6 * t1 + 0.4 * t2),
            )
        }
        "mov.fan_out" => {
            // Abanico simétrico en V según la posición del fixture
            let spread = (phase.rem_euclid(1.0) - 0.5) * 2.0;
            (0.5 + amp * spread, 0.42 + amp * 0.35 * spread.abs())
        }
        "mov.fan_breath" => {
            let spread = (phase.rem_euclid(1.0) - 0.5) * 2.0;
            let breath = 0.25 + 0.75 * (0.5 + 0.5 * theta.sin());
            (0.5 + amp * spread * breath, 0.5 + amp * 0.4 * (theta.cos()))
        }
        "mov.tilt_drop" => {
            let drop = (theta / TAU).rem_euclid(1.0);
            (0.5, 0.2 + amp * 1.4 * drop)
        }
        "mov.flyout" => {
            let u = (theta / TAU).rem_euclid(1.0);
            let tilt = 0.85 - amp * 1.5 * u;
            let spread = (phase.rem_euclid(1.0) - 0.5) * 0.5;
            (0.5 + amp * spread, tilt)
        }
        "mov.cross_x" => {
            let dir = if ((phase * 10.0).round() as i64) % 2 == 0 {
                1.0
            } else {
                -1.0
            };
            let s = theta.sin();
            (0.5 + amp * s * dir, 0.5 + amp * 0.75 * s)
        }
        "mov.crowd_scan" => {
            let pan = 0.5 + amp * (triangle(theta / TAU) * 2.0 - 1.0);
            let tilt = 0.62 + amp * 0.22 * (theta * 2.0).sin();
            (pan, tilt)
        }
        "mov.chauvet_totem" => {
            // Modo Totem Chauvet: mantiene los haces estrictamente sobre la pista de baile
            let pan = (0.5 + amp * 0.55 * theta.sin()).clamp(0.24, 0.76);
            let tilt = (0.74 + amp * 0.35 * (theta * 1.5).cos()).clamp(0.54, 0.94);
            (pan, tilt)
        }
        "mov.chauvet_ils_sync" => {
            let pan = 0.5 + amp * 0.78 * (theta + phase * 0.5).sin();
            let tilt = 0.52 + amp * 0.48 * (theta * 2.0 + phase * 0.5).cos();
            (pan, tilt)
        }
        _ => (0.5, 0.5),
    };
    (pan.clamp(0.01, 0.99), tilt.clamp(0.01, 0.99))
}

fn scale_between(value: f32, low: u8, high: u8) -> u8 {
    let t = value.clamp(0.0, 1.0);
    let low = f32::from(low);
    let high = f32::from(high);
    (low + (high - low) * t).round().clamp(0.0, 255.0) as u8
}

/// Estado visual instantáneo de un fixture para el visualizador 3D.
#[derive(Debug, Clone, Serialize)]
pub struct FixtureVisualState {
    /// Identificador único del fixture parcheado.
    pub id: String,
    /// Nombre visible del fixture.
    pub name: String,
    /// Categoría del perfil (Moving Head, Beam, Wash, PAR, Strobe, Laser, etc.).
    pub category: String,
    /// Grupo al que pertenece el fixture.
    pub group: String,
    /// Dirección DMX inicial (1..=512).
    pub address: u16,
    /// Posición horizontal normalizada (0..=1).
    pub pan: f32,
    /// Posición vertical normalizada (0..=1).
    pub tilt: f32,
    /// Canal rojo (0..=255).
    pub r: u8,
    /// Canal verde (0..=255).
    pub g: u8,
    /// Canal azul (0..=255).
    pub b: u8,
    /// Canal blanco (0..=255).
    pub w: u8,
    /// Intensidad final tras dimmer, máster, nivel y blackout (0..=1).
    pub dimmer: f32,
    /// Intensidad de strobe (0..=1).
    pub strobe: f32,
    /// Identificador del pad de movimiento activo.
    pub movement: String,
    /// Identificador del pad de efecto activo.
    pub effect: String,
}

#[allow(clippy::too_many_arguments)]
fn evaluate_fixture(
    fixture: &PatchedFixture,
    show: &LightShow,
    t: f32,
    fixture_index: usize,
    fixture_count: usize,
    custom_move: Option<&CustomMovement>,
    custom_fx: Option<&CustomEffect>,
) -> (f32, f32, Look, f32) {
    let (mut pan, mut tilt) = if let Some(custom) = custom_move {
        custom_movement_pose(
            custom,
            fixture_index,
            fixture_count,
            t,
            show.movement_speed,
            show.movement_size,
        )
    } else {
        movement_pose(
            &fixture.movement,
            t,
            show.movement_speed,
            show.movement_size,
            fixture_index as f32 * 0.12,
        )
    };
    if fixture.invert_pan {
        pan = 1.0 - pan;
    }
    if fixture.invert_tilt {
        tilt = 1.0 - tilt;
    }
    let phase = fixture_index as f32 * 0.17;
    let mut look = if let Some(custom) = custom_fx {
        custom_effect_look(custom, fixture_index, fixture_count, t, show.effect_speed)
    } else {
        base_effect(&fixture.effect, t, show.effect_speed, show.bpm, phase)
    };
    if let Some(override_id) = &show.override_effect
        && (show.override_targets.is_empty()
            || show.override_targets.iter().any(|id| id == &fixture.id))
    {
        if let Some(custom) = show.custom_effect(override_id) {
            look = custom_effect_look(custom, fixture_index, fixture_count, t, show.effect_speed);
        } else {
            look = apply_override(look, override_id, t, show.effect_speed, show.bpm, phase);
        }
    }
    let master = if show.blackout {
        0.0
    } else {
        show.master.clamp(0.0, 1.0) * fixture.level.clamp(0.0, 1.0)
    };
    (pan, tilt, look, master)
}

#[allow(clippy::too_many_arguments)]
fn apply_fixture(
    buffer: &mut [u8; UNIVERSE_CHANNELS],
    fixture: &PatchedFixture,
    profile: &FixtureProfile,
    show: &LightShow,
    t: f32,
    fixture_index: usize,
    fixture_count: usize,
    custom_move: Option<&CustomMovement>,
    custom_fx: Option<&CustomEffect>,
) {
    let Some(mode) = profile.mode(fixture.mode_index) else {
        return;
    };
    let start = usize::from(fixture.address).saturating_sub(1);
    if fixture.address == 0 || start >= UNIVERSE_CHANNELS {
        return;
    }
    let (pan, tilt, look, master) = evaluate_fixture(
        fixture,
        show,
        t,
        fixture_index,
        fixture_count,
        custom_move,
        custom_fx,
    );
    let has_dimmer = mode
        .channels
        .iter()
        .any(|channel| channel.function == ChannelFunction::Dimmer);
    let has_white = mode
        .channels
        .iter()
        .any(|channel| channel.function == ChannelFunction::White);
    let has_pan_fine = mode
        .channels
        .iter()
        .any(|channel| channel.function == ChannelFunction::PanFine);
    let has_tilt_fine = mode
        .channels
        .iter()
        .any(|channel| channel.function == ChannelFunction::TiltFine);

    let (mut r, mut g, mut b, mut w) = (look.r, look.g, look.b, look.w);
    if !has_white {
        if w > 0 && r == 0 && g == 0 && b == 0 {
            r = w;
            g = w;
            b = w;
        }
        w = 0;
    }
    let color_scale = if has_dimmer {
        1.0
    } else {
        master * look.dimmer
    };
    let scale_color =
        |value: u8| -> u8 { (f32::from(value) * color_scale).round().clamp(0.0, 255.0) as u8 };
    let dimmer_value = (look.dimmer * master * 255.0).round().clamp(0.0, 255.0) as u8;

    for (offset, channel) in mode.channels.iter().enumerate() {
        let index = start + offset;
        if index >= UNIVERSE_CHANNELS {
            break;
        }
        let value = match channel.function {
            ChannelFunction::Pan => {
                let raw = (pan.clamp(0.0, 1.0) * 65535.0).round() as u32;
                if has_pan_fine {
                    (raw >> 8) as u8
                } else {
                    (pan.clamp(0.0, 1.0) * 255.0).round() as u8
                }
            }
            ChannelFunction::PanFine => {
                let raw = (pan.clamp(0.0, 1.0) * 65535.0).round() as u32;
                (raw & 0xFF) as u8
            }
            ChannelFunction::Tilt => {
                let raw = (tilt.clamp(0.0, 1.0) * 65535.0).round() as u32;
                if has_tilt_fine {
                    (raw >> 8) as u8
                } else {
                    (tilt.clamp(0.0, 1.0) * 255.0).round() as u8
                }
            }
            ChannelFunction::TiltFine => {
                let raw = (tilt.clamp(0.0, 1.0) * 65535.0).round() as u32;
                (raw & 0xFF) as u8
            }
            ChannelFunction::Dimmer => dimmer_value,
            ChannelFunction::Shutter => {
                if look.strobe > 0.01 {
                    if let Some([low, high]) = channel.strobe_range {
                        scale_between(look.strobe, low, high)
                    } else {
                        channel.open_value.unwrap_or(255)
                    }
                } else {
                    channel.open_value.unwrap_or(255)
                }
            }
            ChannelFunction::Strobe => {
                if look.strobe > 0.01 {
                    let [low, high] = channel.strobe_range.unwrap_or([1, 255]);
                    scale_between(look.strobe, low, high)
                } else {
                    0
                }
            }
            ChannelFunction::Red => scale_color(r),
            ChannelFunction::Green => scale_color(g),
            ChannelFunction::Blue => scale_color(b),
            ChannelFunction::White => scale_color(w),
            ChannelFunction::Amber => {
                // Alimenta canal Ámbar en fixtures RGBAW+UV (ej. Chauvet SlimPAR Pro H)
                let warm = r.min(g.saturating_mul(2)).saturating_sub(b);
                scale_color(warm)
            }
            ChannelFunction::Ultraviolet => {
                // Alimenta canal UV en tonos violeta / azul profundo
                let uv = b.min(r.saturating_mul(2)).saturating_sub(g);
                scale_color(uv)
            }
            ChannelFunction::ColorWheel => look.wheel,
            ChannelFunction::Gobo | ChannelFunction::Prism | ChannelFunction::Frost => 0,
            ChannelFunction::Focus | ChannelFunction::Zoom => 128,
            ChannelFunction::Speed => 0,
            ChannelFunction::Effect | ChannelFunction::Macro | ChannelFunction::Other => 0,
        };
        buffer[index] = value;
    }
}

/// Controlador en tiempo real de un show LightShow.
pub struct LightShowController {
    show: LightShow,
    builtins: Vec<FixtureProfile>,
    senders: HashMap<String, UniverseSender>,
    usb_senders: HashMap<String, UsbDmxSender>,
    chauvet_xpress: ChauvetXpressBridge,
    path: Option<PathBuf>,
    started: Instant,
    last_output: Instant,
    last_save: Instant,
    dirty: bool,
    was_enabled: bool,
}

impl LightShowController {
    /// Crea un controlador con un show y una ruta opcional de autosave.
    #[must_use]
    pub fn new(show: LightShow, path: Option<PathBuf>) -> Self {
        let mut show = show;
        show.clear_runtime();
        Self {
            show,
            builtins: builtin_profiles(),
            senders: HashMap::new(),
            usb_senders: HashMap::new(),
            chauvet_xpress: ChauvetXpressBridge::new(),
            path,
            started: Instant::now(),
            last_output: Instant::now() - Duration::from_secs(1),
            last_save: Instant::now() - Duration::from_secs(1),
            dirty: false,
            was_enabled: false,
        }
    }

    /// Estado actual del puente nativo Chauvet DJ Xpress (`efk_hardware.dll`).
    #[must_use]
    pub fn chauvet_xpress_status(&self) -> ChauvetXpressStatus {
        self.chauvet_xpress.status()
    }

    /// Carga el show desde disco o devuelve el show por defecto.
    #[must_use]
    pub fn load_or_default(path: PathBuf) -> Self {
        let show = std::fs::read_to_string(&path)
            .ok()
            .and_then(|text| serde_json::from_str::<LightShow>(&text).ok())
            .map_or_else(LightShow::default, |mut show| {
                show.clear_runtime();
                show
            });
        Self::new(show, Some(path))
    }

    /// Referencia al show actual.
    #[must_use]
    pub fn show(&self) -> &LightShow {
        &self.show
    }

    /// Catálogo completo: perfiles integrados + perfiles personalizados/OFL.
    #[must_use]
    pub fn profiles(&self) -> Vec<FixtureProfile> {
        let mut list = self.builtins.clone();
        for profile in &self.show.custom_profiles {
            if let Some(existing) = list.iter_mut().find(|item| item.id == profile.id) {
                *existing = profile.clone();
            } else {
                list.push(profile.clone());
            }
        }
        list
    }

    /// Launchpad de movimientos: integrados + movimientos personalizados.
    #[must_use]
    pub fn all_movement_pads(&self) -> Vec<PadInfo> {
        let mut pads = movement_pads();
        pads.extend(self.show.custom_movements.iter().map(custom_movement_pad));
        pads
    }

    /// Launchpad de efectos/colores: integrados + efectos personalizados.
    #[must_use]
    pub fn all_effect_pads(&self) -> Vec<PadInfo> {
        let mut pads = effect_pads();
        pads.extend(self.show.custom_effects.iter().map(custom_effect_pad));
        pads
    }

    /// Reemplaza la configuración del show (universos, parcheo, perfiles, controles).
    pub fn replace_show(&mut self, mut show: LightShow) -> Result<(), String> {
        show.clear_runtime();
        show.schema_version = SHOW_SCHEMA_VERSION;
        let builtins = &self.builtins;
        show.validate(builtins)?;
        let old_override = self.show.override_effect.clone();
        let old_targets = self.show.override_targets.clone();
        self.show = show;
        self.show.override_effect = old_override;
        self.show.override_targets = old_targets;
        self.dirty = true;
        Ok(())
    }

    /// Aplica un pad de movimiento o efecto a los fixtures seleccionados (o a todos).
    pub fn apply_pad(&mut self, kind: &str, pad_id: &str) -> Result<(), String> {
        match kind {
            "movement" => {
                if !is_valid_movement_pad(pad_id) && self.show.custom_movement(pad_id).is_none() {
                    return Err(format!("Pad de movimiento desconocido: {pad_id}"));
                }
            }
            "effect" => {
                if !is_valid_effect_pad(pad_id) && self.show.custom_effect(pad_id).is_none() {
                    return Err(format!("Pad de efecto desconocido: {pad_id}"));
                }
            }
            other => return Err(format!("Tipo de pad desconocido: {other}")),
        }
        let selected: HashSet<String> = self.show.selected_fixture_ids.iter().cloned().collect();
        let target_all = selected.is_empty();
        for fixture in &mut self.show.fixtures {
            if !target_all && !selected.contains(&fixture.id) {
                continue;
            }
            if kind == "movement" {
                fixture.movement = pad_id.to_owned();
            } else {
                fixture.effect = pad_id.to_owned();
            }
        }
        self.dirty = true;
        Ok(())
    }

    /// Activa o libera la capa temporal de efecto/color.
    pub fn set_override(&mut self, pad: Option<String>) -> Result<(), String> {
        match pad {
            Some(pad_id) => {
                if !is_valid_effect_pad(&pad_id) && self.show.custom_effect(&pad_id).is_none() {
                    return Err(format!("Pad de efecto desconocido: {pad_id}"));
                }
                let targets = if self.show.selected_fixture_ids.is_empty() {
                    self.show
                        .fixtures
                        .iter()
                        .map(|fixture| fixture.id.clone())
                        .collect()
                } else {
                    self.show.selected_fixture_ids.clone()
                };
                self.show.override_effect = Some(pad_id);
                self.show.override_targets = targets;
            }
            None => {
                self.show.override_effect = None;
                self.show.override_targets.clear();
            }
        }
        Ok(())
    }

    /// Actualiza controles globales de la consola.
    ///
    /// La firma refleja los siete controles expuestos por la consola de pads.
    #[allow(clippy::too_many_arguments)]
    pub fn set_controls(
        &mut self,
        master: f32,
        blackout: bool,
        output_enabled: bool,
        bpm: f32,
        movement_size: f32,
        movement_speed: f32,
        effect_speed: f32,
    ) {
        self.show.master = master.clamp(0.0, 1.0);
        self.show.blackout = blackout;
        self.show.output_enabled = output_enabled;
        self.show.bpm = bpm.clamp(40.0, 240.0);
        self.show.movement_size = movement_size.clamp(0.0, 1.5);
        self.show.movement_speed = movement_speed.clamp(0.1, 4.0);
        self.show.effect_speed = effect_speed.clamp(0.1, 4.0);
        self.dirty = true;
    }

    /// Importa un perfil de Open Fixture Library y lo guarda en el show.
    pub fn import_ofl(&mut self, path: &str, json_text: &str) -> Result<FixtureProfile, String> {
        let profile = profile_from_ofl(path, json_text)?;
        self.add_profile(profile.clone())?;
        Ok(profile)
    }

    /// Añade o reemplaza un perfil personalizado.
    pub fn add_profile(&mut self, profile: FixtureProfile) -> Result<(), String> {
        if profile.id.trim().is_empty() || profile.name.trim().is_empty() {
            return Err("El perfil necesita id y nombre".to_owned());
        }
        if profile.modes.is_empty() || profile.modes.iter().all(|mode| mode.channels.is_empty()) {
            return Err("El perfil necesita al menos un canal".to_owned());
        }
        if let Some(existing) = self
            .show
            .custom_profiles
            .iter_mut()
            .find(|item| item.id == profile.id)
        {
            *existing = profile;
        } else {
            self.show.custom_profiles.push(profile);
        }
        self.dirty = true;
        Ok(())
    }

    /// Estado de los universos para la interfaz.
    #[must_use]
    pub fn universe_status(&self) -> Vec<UniverseStatus> {
        self.show
            .universes
            .iter()
            .map(|universe| {
                let (sent, error) = if universe.transport == "usb_chauvet" {
                    (
                        self.chauvet_xpress.sent(),
                        self.chauvet_xpress.error().map(str::to_owned),
                    )
                } else if UsbDmxProtocol::from_transport(&universe.transport).is_some() {
                    let sender = self.usb_senders.get(&universe.id);
                    (
                        sender.map_or(0, UsbDmxSender::sent),
                        sender.and_then(|s| s.error().map(str::to_owned)),
                    )
                } else {
                    let sender = self.senders.get(&universe.id);
                    (
                        sender.map_or(0, UniverseSender::sent),
                        sender.and_then(|s| s.error().map(str::to_owned)),
                    )
                };
                UniverseStatus {
                    id: universe.id.clone(),
                    name: universe.name.clone(),
                    artnet_universe: universe.artnet_universe,
                    target: universe.target.clone(),
                    transport: if universe.transport.is_empty() {
                        default_transport()
                    } else {
                        universe.transport.clone()
                    },
                    usb_port: universe.usb_port.clone(),
                    enabled: universe.enabled,
                    sent,
                    error,
                }
            })
            .collect()
    }

    /// Estado visual instantáneo de todos los fixtures para el visualizador 3D.
    /// Funciona aunque la salida Art-Net esté desactivada para programar shows offline.
    #[must_use]
    pub fn live_fixture_states(&self, now: Instant) -> Vec<FixtureVisualState> {
        let t = now.duration_since(self.started).as_secs_f32();
        let fixture_count = self.show.fixtures.len();
        self.show
            .fixtures
            .iter()
            .enumerate()
            .map(|(fixture_index, fixture)| {
                let category = self
                    .show
                    .profile_for(&self.builtins, &fixture.profile_id)
                    .map_or_else(|| "Moving Head".to_owned(), |p| p.category.clone());
                let custom_move = self.show.custom_movement(&fixture.movement);
                let custom_fx = self.show.custom_effect(&fixture.effect);
                let (pan, tilt, look, master) = evaluate_fixture(
                    fixture,
                    &self.show,
                    t,
                    fixture_index,
                    fixture_count,
                    custom_move,
                    custom_fx,
                );
                let dimmer = (look.dimmer * master).clamp(0.0, 1.0);
                FixtureVisualState {
                    id: fixture.id.clone(),
                    name: fixture.name.clone(),
                    category,
                    group: fixture.group.clone(),
                    address: fixture.address,
                    pan,
                    tilt,
                    r: look.r,
                    g: look.g,
                    b: look.b,
                    w: look.w,
                    dimmer,
                    strobe: look.strobe,
                    movement: fixture.movement.clone(),
                    effect: fixture.effect.clone(),
                }
            })
            .collect()
    }

    /// Calcula los 512 canales de cada universo en el instante actual.
    #[must_use]
    pub fn compute_universes(&self, now: Instant) -> Vec<[u8; UNIVERSE_CHANNELS]> {
        let t = now.duration_since(self.started).as_secs_f32();
        let mut buffers: Vec<[u8; UNIVERSE_CHANNELS]> = self
            .show
            .universes
            .iter()
            .map(|_| [0u8; UNIVERSE_CHANNELS])
            .collect();
        let fixture_count = self.show.fixtures.len();
        for (fixture_index, fixture) in self.show.fixtures.iter().enumerate() {
            let Some(universe_index) = self
                .show
                .universes
                .iter()
                .position(|universe| universe.id == fixture.universe_id)
            else {
                continue;
            };
            let Some(profile) = self.show.profile_for(&self.builtins, &fixture.profile_id) else {
                continue;
            };
            let custom_move = self.show.custom_movement(&fixture.movement);
            let custom_fx = self.show.custom_effect(&fixture.effect);
            apply_fixture(
                &mut buffers[universe_index],
                fixture,
                profile,
                &self.show,
                t,
                fixture_index,
                fixture_count,
                custom_move,
                custom_fx,
            );
        }
        buffers
    }

    /// Avanza animaciones y envía Art-Net o USB DMX a unos 30-35 fps.
    pub fn tick(&mut self, now: Instant) {
        if !self.show.output_enabled {
            if self.was_enabled {
                let zero = [0u8; UNIVERSE_CHANNELS];
                for universe in &self.show.universes {
                    if let Some(sender) = self.senders.get_mut(&universe.id) {
                        let _ = sender.update(&zero);
                    }
                    if let Some(usb_sender) = self.usb_senders.get_mut(&universe.id) {
                        let _ = usb_sender.update(&zero);
                    }
                }
                self.chauvet_xpress.blackout_all();
                self.was_enabled = false;
            }
            return;
        }
        if now.duration_since(self.last_output) < Duration::from_millis(28) {
            return;
        }
        self.last_output = now;
        self.was_enabled = true;
        let buffers = self.compute_universes(now);
        let mut chauvet_used = false;
        for (index, universe) in self.show.universes.iter().enumerate() {
            if !universe.enabled {
                continue;
            }
            if universe.transport == "usb_chauvet" {
                self.senders.remove(&universe.id);
                self.usb_senders.remove(&universe.id);
                self.chauvet_xpress
                    .stage_universe(usize::from(universe.artnet_universe), &buffers[index]);
                chauvet_used = true;
            } else if let Some(usb_proto) = UsbDmxProtocol::from_transport(&universe.transport) {
                self.senders.remove(&universe.id);
                let usb_sender = self.usb_senders.entry(universe.id.clone()).or_default();
                if let Err(err) = usb_sender.configure(&universe.usb_port, usb_proto) {
                    log::warn!("{err}");
                    continue;
                }
                usb_sender.update(&buffers[index]);
            } else {
                self.usb_senders.remove(&universe.id);
                let sender = self.senders.entry(universe.id.clone()).or_default();
                if let Err(err) = sender.configure(&universe.target, universe.artnet_universe) {
                    log::warn!("{err}");
                    continue;
                }
                sender.update(&buffers[index]);
            }
        }
        if chauvet_used {
            self.chauvet_xpress.flush();
        }
    }

    /// Guarda el show en disco si hay cambios (con throttle salvo `force`).
    pub fn save_if_dirty(&mut self, force: bool) -> Result<(), String> {
        if !self.dirty {
            return Ok(());
        }
        let now = Instant::now();
        if !force && now.duration_since(self.last_save) < Duration::from_millis(800) {
            return Ok(());
        }
        let Some(path) = &self.path else {
            self.dirty = false;
            return Ok(());
        };
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent).map_err(|err| err.to_string())?;
        }
        let mut to_save = self.show.clone();
        to_save.schema_version = SHOW_SCHEMA_VERSION;
        to_save.clear_runtime();
        let json = serde_json::to_string_pretty(&to_save).map_err(|err| err.to_string())?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, json).map_err(|err| err.to_string())?;
        if path.exists() {
            let _ = std::fs::remove_file(path);
        }
        std::fs::rename(&tmp, path).map_err(|err| err.to_string())?;
        self.last_save = now;
        self.dirty = false;
        Ok(())
    }

    /// Ruta de autosave usada por el controlador.
    #[must_use]
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_profiles_have_valid_channels() {
        let profiles = builtin_profiles();
        assert!(profiles.len() >= 6);
        for profile in &profiles {
            assert!(!profile.modes.is_empty(), "{} sin modos", profile.id);
            for mode in &profile.modes {
                assert!(!mode.channels.is_empty(), "{} modo vacío", profile.id);
            }
        }
    }

    #[test]
    fn parses_ofl_sharpy_modes() {
        let json = r#"{
            "name": "Sharpy",
            "categories": ["Moving Head", "Color Changer"],
            "availableChannels": {
                "Pan": { "capability": { "type": "Pan" }, "fineChannelAliases": ["Pan fine"] },
                "Tilt": { "capability": { "type": "Tilt" }, "fineChannelAliases": ["Tilt fine"] },
                "Dimmer": { "capability": { "type": "Intensity" } },
                "Shutter / Strobe": { "capabilities": [
                    { "dmxRange": [0, 7], "type": "ShutterStrobe", "shutterEffect": "Closed" },
                    { "dmxRange": [8, 15], "type": "ShutterStrobe", "shutterEffect": "Open" },
                    { "dmxRange": [16, 131], "type": "ShutterStrobe", "shutterEffect": "Strobe" }
                ] }
            },
            "modes": [
                { "name": "Standard", "channels": ["Pan", "Pan fine", "Tilt", "Tilt fine", "Dimmer", "Shutter / Strobe"] }
            ]
        }"#;
        let profile = profile_from_ofl("clay-paky/sharpy.json", json).expect("perfil OFL");
        assert_eq!(profile.manufacturer, "Clay Paky");
        assert_eq!(profile.name, "Sharpy");
        let mode = &profile.modes[0];
        assert_eq!(mode.channels.len(), 6);
        assert_eq!(mode.channels[1].function, ChannelFunction::PanFine);
        assert_eq!(mode.channels[5].function, ChannelFunction::Shutter);
        assert_eq!(mode.channels[5].open_value, Some(11));
        assert_eq!(mode.channels[5].strobe_range, Some([16, 131]));
    }

    #[test]
    fn engine_renders_movement_and_override_layer() {
        let mut show = LightShow::default();
        let profile = builtin_profiles()
            .into_iter()
            .find(|p| p.id == "builtin:par_rgbw")
            .expect("par");
        show.custom_profiles.push(profile);
        show.fixtures.push(PatchedFixture {
            id: "f1".to_owned(),
            name: "PAR 1".to_owned(),
            profile_id: "builtin:par_rgbw".to_owned(),
            mode_index: 0,
            universe_id: "u1".to_owned(),
            address: 1,
            group: "Frente".to_owned(),
            movement: "mov.center".to_owned(),
            effect: "fx.red".to_owned(),
            invert_pan: false,
            invert_tilt: false,
            level: 1.0,
        });
        show.selected_fixture_ids = vec!["f1".to_owned()];
        let mut controller = LightShowController::new(show, None);
        controller
            .set_override(Some("fx.strobe".to_owned()))
            .expect("override");
        let now = Instant::now() + Duration::from_millis(100);
        let frames = controller.compute_universes(now);
        // PAR RGBW 6CH: Dimmer, Strobe, R, G, B, W. Rojo base + strobe override.
        assert!(frames[0][0] > 0, "dimmer activo");
        assert!(frames[0][1] > 0, "strobe superpuesto");
        assert!(frames[0][2] > 0, "rojo base conservado");
        controller.set_override(None).expect("release");
        let base = controller.compute_universes(now);
        assert_eq!(base[0][1], 0, "sin strobe al soltar");
        assert!(base[0][2] > 0, "vuelve el rojo base");
    }

    #[test]
    fn rejects_fixture_outside_universe() {
        let mut show = LightShow::default();
        show.fixtures.push(PatchedFixture {
            id: "f1".to_owned(),
            name: "Beam".to_owned(),
            profile_id: "builtin:beam16".to_owned(),
            mode_index: 0,
            universe_id: "u1".to_owned(),
            address: 510,
            group: String::new(),
            movement: "mov.center".to_owned(),
            effect: "fx.white".to_owned(),
            invert_pan: false,
            invert_tilt: false,
            level: 1.0,
        });
        let builtins = builtin_profiles();
        assert!(show.validate(&builtins).is_err());
    }

    #[test]
    fn custom_pads_are_saved_in_launchpad_and_rendered() {
        let mut show = LightShow::default();
        show.custom_movements.push(CustomMovement {
            id: "custom.mov.cuadrado".to_owned(),
            label: "Cuadrado".to_owned(),
            shape: "square".to_owned(),
            width: 0.8,
            height: 0.8,
            speed: 1.0,
            phase_spread: 0.0,
            reverse: false,
            mirror: false,
        });
        show.custom_effects.push(CustomEffect {
            id: "custom.fx.strobe-rojo".to_owned(),
            label: "Strobe rojo".to_owned(),
            colors: vec!["#ff0000".to_owned()],
            color_mode: "solid".to_owned(),
            dimmer_mode: "strobe".to_owned(),
            speed: 1.0,
            spread: 0.0,
            depth: 0.8,
        });
        show.fixtures.push(PatchedFixture {
            id: "f1".to_owned(),
            name: "PAR 1".to_owned(),
            profile_id: "builtin:par_rgbw".to_owned(),
            mode_index: 0,
            universe_id: "u1".to_owned(),
            address: 1,
            group: String::new(),
            movement: "custom.mov.cuadrado".to_owned(),
            effect: "custom.fx.strobe-rojo".to_owned(),
            invert_pan: false,
            invert_tilt: false,
            level: 1.0,
        });
        let mut controller = LightShowController::new(show, None);
        assert!(
            controller
                .all_movement_pads()
                .iter()
                .any(|pad| pad.id == "custom.mov.cuadrado" && pad.custom)
        );
        assert!(
            controller
                .all_effect_pads()
                .iter()
                .any(|pad| pad.id == "custom.fx.strobe-rojo" && pad.custom)
        );
        controller
            .apply_pad("movement", "custom.mov.cuadrado")
            .expect("aplicar movimiento propio");
        controller
            .apply_pad("effect", "custom.fx.strobe-rojo")
            .expect("aplicar efecto propio");
        let now = Instant::now() + Duration::from_millis(250);
        let frames = controller.compute_universes(now);
        // PAR RGBW: Dimmer, Strobe, R, G, B, W.
        assert!(frames[0][0] > 0, "dimmer activo");
        assert!(frames[0][1] > 0, "strobe propio activo");
        assert!(frames[0][2] > 0, "color rojo propio activo");
    }

    #[test]
    fn live_fixture_states_preserves_order_and_blackout() {
        let mut show = LightShow {
            output_enabled: false,
            ..LightShow::default()
        };
        show.fixtures.push(PatchedFixture {
            id: "f-a".to_owned(),
            name: "Beam Izq".to_owned(),
            profile_id: "builtin:beam16".to_owned(),
            mode_index: 0,
            universe_id: "u1".to_owned(),
            address: 1,
            group: "Truss".to_owned(),
            movement: "mov.fan_out".to_owned(),
            effect: "fx.red".to_owned(),
            invert_pan: false,
            invert_tilt: false,
            level: 1.0,
        });
        show.fixtures.push(PatchedFixture {
            id: "f-b".to_owned(),
            name: "Beam Der".to_owned(),
            profile_id: "builtin:beam16".to_owned(),
            mode_index: 0,
            universe_id: "u1".to_owned(),
            address: 17,
            group: "Truss".to_owned(),
            movement: "mov.fan_out".to_owned(),
            effect: "fx.blue".to_owned(),
            invert_pan: false,
            invert_tilt: false,
            level: 1.0,
        });
        let mut controller = LightShowController::new(show, None);
        let now = Instant::now() + Duration::from_millis(200);
        let states = controller.live_fixture_states(now);
        assert_eq!(states.len(), 2);
        assert_eq!(states[0].id, "f-a");
        assert_eq!(states[1].id, "f-b");
        assert!(states[0].r > 0 && states[0].dimmer > 0.5);
        assert!(states[1].b > 0 && states[1].dimmer > 0.5);

        controller.set_controls(1.0, true, false, 120.0, 1.0, 1.0, 1.0);
        let black = controller.live_fixture_states(now);
        assert_eq!(black[0].dimmer, 0.0);
        assert_eq!(black[1].dimmer, 0.0);
    }

    #[test]
    fn chauvet_profiles_and_amber_uv_channels_work() {
        let profiles = builtin_profiles();
        assert!(
            profiles
                .iter()
                .any(|p| p.id == "builtin:chauvet_intimidator_spot_260")
        );
        assert!(
            profiles
                .iter()
                .any(|p| p.id == "builtin:chauvet_slimpar_pro_h")
        );
        let mut show = LightShow::default();
        show.fixtures.push(PatchedFixture {
            id: "c1".to_owned(),
            name: "SlimPAR".to_owned(),
            profile_id: "builtin:chauvet_slimpar_pro_h".to_owned(),
            mode_index: 0,
            universe_id: "u1".to_owned(),
            address: 1,
            group: "Chauvet".to_owned(),
            movement: "mov.chauvet_totem".to_owned(),
            effect: "fx.chauvet_ils_warm".to_owned(),
            invert_pan: false,
            invert_tilt: false,
            level: 1.0,
        });
        let controller = LightShowController::new(show, None);
        let frames = controller.compute_universes(Instant::now() + Duration::from_millis(200));
        // SlimPAR Pro H 12CH: ch5 (index 4) es Ámbar
        assert!(frames[0][4] > 0, "canal Ámbar activo en preset cálido");
        let states = controller.live_fixture_states(Instant::now() + Duration::from_millis(200));
        assert!(
            states[0].tilt >= 0.54 && states[0].tilt <= 0.94,
            "Totem Mode limita tilt a pista"
        );
    }
}
