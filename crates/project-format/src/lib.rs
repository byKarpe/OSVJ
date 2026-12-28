//! Formato de proyecto: serialización versionada, escritura atómica y autosave.
//!
//! # Responsabilidad
//!
//! Garantizar que un proyecto guardado se pueda abrir, validar y migrar sin
//! pérdida de datos.
//!
//! # Reglas
//!
//! - Depende de `project-model` y `diagnostics`; nunca de motores.
//! - Se escribe en un temporal del mismo volumen y se renombra al final.
//! - Un proyecto de versión futura se rechaza en lugar de reinterpretarse.

use project_model::{Composition, SCHEMA_VERSION};
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

/// Extensión de los proyectos.
pub const EXTENSION: &str = "osvj";

/// Error de persistencia.
#[derive(Debug)]
pub enum Error {
    /// Error de entrada/salida.
    Io(String),
    /// JSON inválido.
    Json(String),
    /// Proyecto creado por una versión más reciente.
    SchemaTooNew {
        /// Versión del fichero.
        found: u32,
        /// Versión que entiende este binario.
        supported: u32,
    },
    /// Proyecto estructuralmente inválido.
    Invalid(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "error de disco: {e}"),
            Self::Json(e) => write!(f, "proyecto ilegible: {e}"),
            Self::SchemaTooNew { found, supported } => write!(
                f,
                "el proyecto es de una versión más reciente ({found} > {supported}); actualiza OpenSource VJ"
            ),
            Self::Invalid(e) => write!(f, "proyecto inválido: {e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value.to_string())
    }
}

impl From<serde_json::Error> for Error {
    fn from(value: serde_json::Error) -> Self {
        Self::Json(value.to_string())
    }
}

/// Guarda un proyecto de forma atómica.
pub fn save(comp: &Composition, path: &Path) -> Result<(), Error> {
    let json = serde_json::to_vec_pretty(comp)?;
    atomic_write(path, &json)?;
    log::info!("proyecto guardado en {}", path.display());
    Ok(())
}

/// Carga un proyecto, validando versión y forma.
pub fn load(path: &Path) -> Result<Composition, Error> {
    let text = fs::read_to_string(path)?;
    let value: serde_json::Value = serde_json::from_str(&text)?;

    let version = value
        .get("schema_version")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0) as u32;

    if version > SCHEMA_VERSION {
        return Err(Error::SchemaTooNew {
            found: version,
            supported: SCHEMA_VERSION,
        });
    }

    let mut comp: Composition = serde_json::from_value(value)?;
    if comp.layers.is_empty() {
        return Err(Error::Invalid("el proyecto no contiene capas".to_owned()));
    }
    comp.normalize();
    log::info!(
        "proyecto cargado desde {} ({} clips)",
        path.display(),
        comp.clip_count()
    );
    Ok(comp)
}

fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), Error> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    let tmp = tmp_path(path);
    {
        use std::io::Write;
        let mut file = fs::File::create(&tmp)?;
        file.write_all(bytes)?;
        file.flush()?;
        let _ = file.sync_all();
    }
    let backup = backup_path(path);
    let had_existing = path.exists();
    if had_existing {
        let _ = fs::remove_file(&backup);
        if let Err(err) = fs::rename(path, &backup) {
            let _ = fs::remove_file(&tmp);
            return Err(Error::Io(err.to_string()));
        }
    }
    if let Err(err) = fs::rename(&tmp, path) {
        // Restaurar el original si no se pudo colocar el nuevo fichero.
        if had_existing {
            let _ = fs::rename(&backup, path);
        }
        let _ = fs::remove_file(&tmp);
        return Err(Error::Io(err.to_string()));
    }
    if had_existing {
        let _ = fs::remove_file(&backup);
    }
    Ok(())
}

fn tmp_path(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "proyecto".to_owned());
    path.with_file_name(format!(".{name}.{}.tmp", std::process::id()))
}

fn backup_path(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "proyecto".to_owned());
    path.with_file_name(format!(".{name}.{}.bak", std::process::id()))
}

/// Guarda el autosave del usuario.
pub fn save_autosave(comp: &Composition) -> Result<(), Error> {
    let path = diagnostics::autosave_path();
    let json = serde_json::to_vec_pretty(comp)?;
    atomic_write(&path, &json)
}

/// Carga el autosave si existe. También recupera el autosave de la versión
/// anterior (Umbral VJ) la primera vez que se abre esta versión.
#[must_use]
pub fn load_autosave() -> Option<Composition> {
    let path = diagnostics::autosave_path();
    if path.exists() {
        return load(&path).ok();
    }
    let legacy = diagnostics::data_dir()
        .parent()
        .map(|base| base.join("UmbralVJ").join("autosave.umbral"))?;
    if legacy.exists() {
        let comp = load(&legacy).ok()?;
        let _ = save_autosave(&comp);
        return Some(comp);
    }
    None
}

/// Borra el autosave.
pub fn clear_autosave() {
    let _ = fs::remove_file(diagnostics::autosave_path());
}

/// Nombre de proyecto a partir de una ruta.
#[must_use]
pub fn project_name(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Sin título".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use project_model::{Composition, EffectConfig, EffectKind};

    fn temp_dir() -> PathBuf {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("osvj-test-{}-{unique}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn round_trip_preserves_document() {
        let dir = temp_dir();
        let path = dir.join("roundtrip.osvj");
        let mut comp = Composition::demo();
        comp.name = "prueba".into();
        comp.bpm = 128.0;
        comp.outputs[0].effect = Some(EffectConfig {
            kind: EffectKind::Invert,
            enabled: true,
            amount: 0.3,
            amount2: 0.7,
            plugin: None,
        });
        save(&comp, &path).unwrap();
        let loaded = load(&path).unwrap();
        assert_eq!(loaded.name, "prueba");
        assert_eq!(loaded.bpm, 128.0);
        assert_eq!(loaded.clip_count(), comp.clip_count());
        assert_eq!(loaded.outputs.len(), comp.outputs.len());
        assert_eq!(loaded.outputs[0].effect, comp.outputs[0].effect);
        let _ = fs::remove_file(path);
    }

    #[test]
    fn future_schema_is_rejected() {
        let dir = temp_dir();
        let path = dir.join("future.osvj");
        fs::write(&path, r#"{"schema_version": 99, "layers": []}"#).unwrap();
        let err = load(&path).unwrap_err();
        assert!(matches!(err, Error::SchemaTooNew { .. }));
        let _ = fs::remove_file(path);
    }

    #[test]
    fn corrupt_json_reports_error() {
        let dir = temp_dir();
        let path = dir.join("broken.osvj");
        fs::write(&path, "{ no es json").unwrap();
        assert!(load(&path).is_err());
        let _ = fs::remove_file(path);
    }

    #[test]
    fn save_leaves_no_temp_files() {
        let dir = temp_dir();
        let path = dir.join("clean.osvj");
        save(&Composition::demo(), &path).unwrap();
        let leftovers: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains(".tmp"))
            .collect();
        assert!(leftovers.is_empty());
        let _ = fs::remove_file(path);
    }
}
