//! Monitor de recursos del equipo: uso de CPU y memoria RAM.
//!
//! En Windows se consultan `GetSystemTimes` y `GlobalMemoryStatusEx`; son
//! llamadas de solo lectura y muy baratas. En otros sistemas se devuelve un
//! valor vacío para no romper la compilación.

#![allow(unsafe_code)] // Dos llamadas Win32 de solo lectura, encapsuladas aquí.

use std::time::{Duration, Instant};

/// Uso instantáneo del sistema.
#[derive(Debug, Clone, Copy, Default)]
pub struct Usage {
    /// Carga de CPU en el intervalo, de 0.0 a 1.0.
    pub cpu: f32,
    /// Memoria RAM en uso, en bytes.
    pub ram_used: u64,
    /// Memoria RAM total, en bytes.
    pub ram_total: u64,
}

impl Usage {
    /// Fracción de RAM en uso (0.0 a 1.0).
    #[must_use]
    pub fn ram_fraction(self) -> f32 {
        if self.ram_total == 0 {
            0.0
        } else {
            (self.ram_used as f64 / self.ram_total as f64).clamp(0.0, 1.0) as f32
        }
    }
}

/// Espacio libre en el volumen que contiene `path`, en bytes.
///
/// Devuelve `None` si no se puede consultar (por ejemplo, en otros sistemas).
#[must_use]
pub fn free_space(path: &std::path::Path) -> Option<u64> {
    platform_free_space(path)
}

#[cfg(windows)]
fn platform_free_space(path: &std::path::Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetDiskFreeSpaceExW(
            directory: *const u16,
            free_bytes: *mut u64,
            total_bytes: *mut u64,
            total_free_bytes: *mut u64,
        ) -> i32;
    }

    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut free = 0u64;
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            wide.as_ptr(),
            &mut free,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    (ok != 0).then_some(free)
}

#[cfg(not(windows))]
fn platform_free_space(_path: &std::path::Path) -> Option<u64> {
    None
}

/// Muestreo periódico de CPU y RAM.
pub struct Resources {
    usage: Usage,
    previous: Option<CpuSample>,
    next_sample: Instant,
}

impl Resources {
    /// Crea el monitor y toma una primera muestra de referencia.
    #[must_use]
    pub fn new() -> Self {
        let mut resources = Self {
            usage: Usage::default(),
            previous: None,
            next_sample: Instant::now(),
        };
        resources.sample();
        resources.next_sample = Instant::now() + Duration::from_millis(500);
        resources
    }

    /// Uso actual (se refresca como máximo cada 500 ms).
    #[must_use]
    pub fn usage(&self) -> Usage {
        self.usage
    }

    /// Refresca la muestra si ha pasado el intervalo.
    ///
    /// Devuelve `true` si hubo una muestra nueva.
    pub fn tick(&mut self) -> bool {
        if Instant::now() < self.next_sample {
            return false;
        }
        self.next_sample = Instant::now() + Duration::from_millis(500);
        self.sample();
        true
    }

    fn sample(&mut self) {
        let (cpu_sample, ram) = platform_sample();
        if let (Some(previous), Some(current)) = (self.previous, cpu_sample) {
            let total = current.total().saturating_sub(previous.total());
            let idle = current.idle.saturating_sub(previous.idle);
            if total > 0 {
                self.usage.cpu = (1.0 - idle as f64 / total as f64).clamp(0.0, 1.0) as f32;
            }
        }
        self.previous = cpu_sample;
        if let Some((used, total)) = ram {
            self.usage.ram_used = used;
            self.usage.ram_total = total;
        }
    }
}

impl Default for Resources {
    fn default() -> Self {
        Self::new()
    }
}

/// Tiempos acumulados del sistema (unidades de 100 ns).
#[derive(Debug, Clone, Copy)]
struct CpuSample {
    idle: u64,
    kernel: u64,
    user: u64,
}

impl CpuSample {
    fn total(self) -> u64 {
        // `kernel` ya incluye el tiempo inactivo.
        self.kernel.saturating_add(self.user)
    }
}

#[cfg(windows)]
fn platform_sample() -> (Option<CpuSample>, Option<(u64, u64)>) {
    use std::mem::{size_of, zeroed};

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct FileTime {
        low: u32,
        high: u32,
    }

    impl FileTime {
        fn value(self) -> u64 {
            (u64::from(self.high) << 32) | u64::from(self.low)
        }
    }

    #[repr(C)]
    struct MemoryStatusEx {
        length: u32,
        memory_load: u32,
        total_phys: u64,
        avail_phys: u64,
        total_page_file: u64,
        avail_page_file: u64,
        total_virtual: u64,
        avail_virtual: u64,
        avail_extended_virtual: u64,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetSystemTimes(idle: *mut FileTime, kernel: *mut FileTime, user: *mut FileTime) -> i32;
        fn GlobalMemoryStatusEx(buffer: *mut MemoryStatusEx) -> i32;
    }

    let cpu = unsafe {
        let mut idle = zeroed::<FileTime>();
        let mut kernel = zeroed::<FileTime>();
        let mut user = zeroed::<FileTime>();
        if GetSystemTimes(&mut idle, &mut kernel, &mut user) != 0 {
            Some(CpuSample {
                idle: idle.value(),
                kernel: kernel.value(),
                user: user.value(),
            })
        } else {
            None
        }
    };

    let ram = unsafe {
        let mut status = zeroed::<MemoryStatusEx>();
        status.length = u32::try_from(size_of::<MemoryStatusEx>()).unwrap_or(0);
        if GlobalMemoryStatusEx(&mut status) != 0 && status.total_phys > 0 {
            Some((
                status.total_phys.saturating_sub(status.avail_phys),
                status.total_phys,
            ))
        } else {
            None
        }
    };

    (cpu, ram)
}

#[cfg(not(windows))]
fn platform_sample() -> (Option<CpuSample>, Option<(u64, u64)>) {
    (None, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_are_in_range() {
        let mut resources = Resources::new();
        for _ in 0..3 {
            std::thread::sleep(Duration::from_millis(120));
            resources.tick();
        }
        let usage = resources.usage();
        assert!((0.0..=1.0).contains(&usage.cpu));
        assert!((0.0..=1.0).contains(&usage.ram_fraction()));
        #[cfg(windows)]
        assert!(usage.ram_total > 0);
    }

    #[test]
    fn free_space_reports_a_volume() {
        let free = free_space(&std::env::temp_dir());
        #[cfg(windows)]
        assert!(free.is_some_and(|bytes| bytes > 0));
        #[cfg(not(windows))]
        assert!(free.is_none());
    }
}
