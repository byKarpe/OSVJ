//! Entrada MIDI: puertos, mensajes y mapeo a comandos del producto.
//!
//! # Responsabilidad
//!
//! Abrir un puerto MIDI de entrada, convertir los mensajes en eventos simples y
//! entregarlos a la shell sin bloquear. El mapeo por defecto está documentado en
//! `docs/CONTROL.md`.
//!
//! # Reglas
//!
//! - Un mensaje MIDI nunca bloquea: entra en una cola y se drena cada frame.
//! - Un dispositivo desconectado no tumba la aplicación: se informa y se puede
//!   reconectar.
//! - Sin puerto seleccionado no se abre ningún dispositivo.

use midir::{Ignore, MidiInput, MidiInputConnection};
use std::sync::mpsc::{Receiver, Sender, channel};

/// Mensaje MIDI ya interpretado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MidiEvent {
    /// Nota pulsada con velocidad.
    NoteOn {
        /// Nota MIDI (0–127).
        note: u8,
        /// Velocidad (1–127).
        velocity: u8,
    },
    /// Nota liberada.
    NoteOff {
        /// Nota MIDI (0–127).
        note: u8,
    },
    /// Control continuo.
    Control {
        /// Número de control (CC).
        controller: u8,
        /// Valor (0–127).
        value: u8,
    },
    /// Rueda de tono (0–16383).
    PitchBend {
        /// Valor absoluto.
        value: u16,
    },
}

impl MidiEvent {
    /// Interpreta un mensaje MIDI crudo.
    #[must_use]
    pub fn parse(message: &[u8]) -> Option<Self> {
        let status = *message.first()?;
        let kind = status & 0xF0;
        match kind {
            0x90 => {
                let note = *message.get(1)?;
                let velocity = *message.get(2)?;
                if velocity == 0 {
                    Some(Self::NoteOff { note })
                } else {
                    Some(Self::NoteOn { note, velocity })
                }
            }
            0x80 => Some(Self::NoteOff {
                note: *message.get(1)?,
            }),
            0xB0 => Some(Self::Control {
                controller: *message.get(1)?,
                value: *message.get(2)?,
            }),
            0xE0 => {
                let low = u16::from(*message.get(1)?);
                let high = u16::from(*message.get(2)?);
                Some(Self::PitchBend {
                    value: high << 7 | low,
                })
            }
            _ => None,
        }
    }

    /// Texto corto para el monitor de la interfaz.
    #[must_use]
    pub fn describe(&self) -> String {
        match self {
            Self::NoteOn { note, velocity } => format!("Nota {note} · vel {velocity}"),
            Self::NoteOff { note } => format!("Nota {note} off"),
            Self::Control { controller, value } => format!("CC {controller} = {value}"),
            Self::PitchBend { value } => format!("Pitch {value}"),
        }
    }
}

/// Gestor de entrada MIDI.
pub struct MidiHub {
    connection: Option<MidiInputConnection<()>>,
    tx: Sender<MidiEvent>,
    rx: Receiver<MidiEvent>,
    ports: Vec<String>,
    connected: Option<String>,
    last: Option<String>,
    error: Option<String>,
}

impl MidiHub {
    /// Crea el gestor sin abrir ningún puerto.
    #[must_use]
    pub fn new() -> Self {
        let (tx, rx) = channel();
        Self {
            connection: None,
            tx,
            rx,
            ports: Vec::new(),
            connected: None,
            last: None,
            error: None,
        }
    }

    /// Relee la lista de puertos disponibles.
    pub fn refresh_ports(&mut self) {
        self.ports.clear();
        match MidiInput::new("OSVJ") {
            Ok(mut input) => {
                input.ignore(Ignore::SysexAndTime);
                for port in input.ports() {
                    match input.port_name(&port) {
                        Ok(name) => self.ports.push(name),
                        Err(err) => {
                            self.error = Some(format!("puerto MIDI sin nombre: {err}"));
                        }
                    }
                }
                self.error = None;
            }
            Err(err) => {
                self.error = Some(format!("MIDI no disponible: {err}"));
            }
        }
    }

    /// Puertos disponibles.
    #[must_use]
    pub fn ports(&self) -> &[String] {
        &self.ports
    }

    /// Puerto conectado, si hay uno.
    #[must_use]
    pub fn connected(&self) -> Option<&str> {
        self.connected.as_deref()
    }

    /// Abre un puerto por índice.
    pub fn connect(&mut self, index: usize) -> Result<String, String> {
        self.disconnect();
        let mut input = MidiInput::new("OSVJ").map_err(|e| format!("MIDI no disponible: {e}"))?;
        input.ignore(Ignore::SysexAndTime);
        let ports = input.ports();
        let port = ports
            .get(index)
            .ok_or_else(|| format!("el puerto MIDI {index} no existe"))?;
        let name = input
            .port_name(port)
            .unwrap_or_else(|_| format!("Puerto {index}"));
        let tx = self.tx.clone();
        let connection = input
            .connect(
                port,
                "OSVJ entrada",
                move |_stamp, message, _| {
                    if let Some(event) = MidiEvent::parse(message) {
                        let _ = tx.send(event);
                    }
                },
                (),
            )
            .map_err(|e| format!("no se pudo abrir «{name}»: {e}"))?;
        self.connection = Some(connection);
        self.connected = Some(name.clone());
        self.error = None;
        log::info!("MIDI: conectado a {name}");
        Ok(name)
    }

    /// Abre un puerto por nombre (para recordar la selección).
    pub fn connect_by_name(&mut self, name: &str) -> Result<String, String> {
        if self.ports.is_empty() {
            self.refresh_ports();
        }
        let index = self
            .ports
            .iter()
            .position(|port| port == name)
            .ok_or_else(|| format!("el puerto MIDI «{name}» no está disponible"))?;
        self.connect(index)
    }

    /// Cierra el puerto actual.
    pub fn disconnect(&mut self) {
        if let Some(connection) = self.connection.take() {
            connection.close();
            self.connected = None;
            log::info!("MIDI: puerto cerrado");
        }
    }

    /// Drena los eventos recibidos.
    pub fn poll(&mut self) -> Vec<MidiEvent> {
        let mut events = Vec::new();
        while let Ok(event) = self.rx.try_recv() {
            self.last = Some(event.describe());
            events.push(event);
        }
        events
    }

    /// Último mensaje recibido, para el monitor.
    #[must_use]
    pub fn last_message(&self) -> Option<&str> {
        self.last.as_deref()
    }

    /// Último error.
    #[must_use]
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }
}

impl Default for MidiHub {
    fn default() -> Self {
        Self::new()
    }
}
