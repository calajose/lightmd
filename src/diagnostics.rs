//! Diagnóstico del entorno y registro best-effort de métricas y eventos.

use std::env;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

pub const APP_DIR_NAME: &str = "lightmd";
pub const LOG_FILE_NAME: &str = "lightmd.log";
pub const MAX_LOG_BYTES: u64 = 1_000_000;

pub fn state_dir() -> PathBuf {
    if let Ok(xdg) = env::var("XDG_STATE_HOME") {
        if !xdg.trim().is_empty() {
            return PathBuf::from(xdg).join(APP_DIR_NAME);
        }
    }
    let home = env::var("HOME")
        .or_else(|_| env::var("USERPROFILE"))
        .unwrap_or_else(|_| ".".to_string());
    PathBuf::from(home)
        .join(".local")
        .join("state")
        .join(APP_DIR_NAME)
}

pub fn log_file() -> PathBuf {
    state_dir().join(LOG_FILE_NAME)
}

pub fn append_entry(message: &str) -> bool {
    let path = log_file();
    let Some(parent) = path.parent() else {
        return false;
    };
    if fs::create_dir_all(parent).is_err() {
        return false;
    }

    if let Ok(meta) = fs::metadata(&path) {
        if meta.len() > MAX_LOG_BYTES {
            let _ = fs::write(&path, b"");
        }
    }

    let epoch_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&path) else {
        return false;
    };

    writeln!(file, "[ts={epoch_secs}] {message}").is_ok()
}

/// US6 / A-65 (spec 011): texto de disponibilidad del arrastre de ficheros
/// según el backend activo. `winit 0.30` no entrega eventos de arrastre en el
/// backend Wayland (rust-windowing/winit#1881); `LIGHTMD_BACKEND=x11` fuerza
/// X11/XWayland (donde sí funciona).
pub fn drag_status_text(wayland_session: bool, force_x11: bool, has_display: bool) -> &'static str {
    if wayland_session && !force_x11 {
        "NO disponible (backend Wayland: winit 0.30 no entrega arrastre; usa LIGHTMD_BACKEND=x11)"
    } else if force_x11 && !has_display {
        "NO disponible (LIGHTMD_BACKEND=x11 sin DISPLAY)"
    } else {
        "disponible (X11/XWayland)"
    }
}

/// Disponibilidad del arrastre en el entorno actual (US6, mitigación de A-65).
pub fn drag_and_drop_status() -> String {
    let wayland_session = !env::var("WAYLAND_DISPLAY").unwrap_or_default().is_empty();
    let force_x11 = env::var("LIGHTMD_BACKEND")
        .map(|v| v.trim().eq_ignore_ascii_case("x11"))
        .unwrap_or(false);
    let has_display = !env::var("DISPLAY").unwrap_or_default().is_empty();
    drag_status_text(wayland_session, force_x11, has_display).to_string()
}

pub fn system_report(app_version: &str) -> String {
    let session = env::var("XDG_SESSION_TYPE").unwrap_or_else(|_| "?".to_string());
    let desktop = env::var("XDG_CURRENT_DESKTOP").unwrap_or_else(|_| "?".to_string());
    let display = env::var("DISPLAY").unwrap_or_else(|_| "-".to_string());
    let wayland = env::var("WAYLAND_DISPLAY").unwrap_or_else(|_| "-".to_string());
    let os_info = format!("{} ({})", env::consts::OS, env::consts::ARCH);

    let mut lines = Vec::new();
    if !app_version.is_empty() {
        lines.push(format!("lightmd {app_version}"));
    }
    lines.push("Motor Rust + egui/eframe (64-bit nativo)".to_string());
    lines.push(format!("Plataforma {os_info}"));
    lines.push(format!("Sesión {session} ({desktop})"));
    lines.push(format!("DISPLAY {display}"));
    lines.push(format!("WAYLAND_DISPLAY {wayland}"));
    if cfg!(target_os = "linux") {
        // US6 / A-65 (spec 011): disponibilidad del arrastre de ficheros según
        // el backend activo (ver `drag_status_text`).
        lines.push(format!("Arrastre de ficheros {}", drag_and_drop_status()));
    }
    if cfg!(target_os = "linux") {
        // Feature `010` / FR-005 (V16): presencia del `.desktop` y del icono
        // instalados, para diagnosticar la asociación del compositor (A-52).
        let desktop_entry =
            crate::registration::applications_dir().join(crate::registration::DESKTOP_FILE_NAME);
        let icon = crate::registration::icon_path();
        lines.push(format!(
            ".desktop {} ({})",
            desktop_entry.display(),
            if desktop_entry.exists() {
                "instalado"
            } else {
                "AUSENTE"
            }
        ));
        lines.push(format!(
            "Icono {} ({})",
            icon.display(),
            if icon.exists() {
                "instalado"
            } else {
                "AUSENTE"
            }
        ));
    }
    lines.push(format!("Log {}", log_file().display()));
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_drag_status_text_por_backend() {
        // US6 / A-65: la disponibilidad del arrastre se deriva del backend.
        assert!(drag_status_text(true, false, true).starts_with("NO disponible"));
        assert!(drag_status_text(true, false, false).starts_with("NO disponible"));
        assert!(drag_status_text(true, true, true).starts_with("disponible"));
        assert!(drag_status_text(false, false, true).starts_with("disponible"));
        assert!(drag_status_text(true, true, false).starts_with("NO disponible"));
    }

    #[test]
    fn test_system_report_contains_expected_fields() {
        // Usa `VERSION` (leída de `Cargo.toml`) para que el test no quede
        // desactualizado en cada subida de versión.
        let report = system_report(crate::VERSION);
        assert!(report.contains(&format!("lightmd {}", crate::VERSION)));
        assert!(report.contains("Motor Rust"));
        assert!(report.contains("Plataforma"));
        assert!(report.contains("Log "));
    }

    #[test]
    fn test_system_report_reports_desktop_integration() {
        // Feature `010` / V16 (Linux): el informe incluye la presencia del
        // `.desktop` y del icono instalados (diagnóstico de A-52).
        if cfg!(target_os = "linux") {
            let report = system_report(crate::VERSION);
            assert!(report.contains(".desktop "));
            assert!(report.contains("Icono "));
        }
    }
}
