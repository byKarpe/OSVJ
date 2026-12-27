//! ABI propia de plugins y adaptadores con aislamiento de proceso.
//!
//! # Responsabilidad
//!
//! Definir el contrato versionado entre el host y extensiones de terceros, y
//! servir de frontera para cualquier adaptador futuro (FFGL, VST, etc.).
//!
//! # Reglas
//!
//! - Depende de `project-model` y `diagnostics`.
//! - La ABI es estable por versión mayor y se valida al cargar.
//! - Un plugin que falla no puede tumbar el host: aislamiento por proceso.
//! - No se promete compatibilidad con ABI de terceros en el MVP.
//!
//! # Pendiente (Fase 6)
//!
//! - Diseño de ABI con handles opacos y negociación de capacidades.
//! - Protocolo host↔sandbox y política de timeouts.
//! - Firma de plugins y verificación de integridad.
