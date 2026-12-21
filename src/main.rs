use lightmd::diagnostics;
use lightmd::registration::APP_ID;
use lightmd::viewer::{load_app_icon, MarkdownViewerApp, APP_NAME, DEFAULT_HEIGHT, DEFAULT_WIDTH};
use lightmd::VERSION;
use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct CliOptions {
    pub file: Option<PathBuf>,
    /// A-18 / FR-018: rutas posicionales adicionales, ignoradas para abrir pero
    /// avisadas en `stderr`.
    pub extra_files: Vec<String>,
    pub show_version: bool,
    pub show_diagnose: bool,
    pub show_help: bool,
    pub debug: bool,
    /// US3 / FR-008: recarga automática al cambiar el fichero (sin persistir).
    pub watch: bool,
}

pub fn parse_cli_args(args: &[String]) -> Result<CliOptions, String> {
    let mut opts = CliOptions::default();
    for arg in args {
        match arg.as_str() {
            "--version" | "-V" => opts.show_version = true,
            "--diagnose" => opts.show_diagnose = true,
            "--debug" => opts.debug = true,
            "--watch" => opts.watch = true,
            "--help" | "-h" => opts.show_help = true,
            // Compatibilidad heredada con flags de v0.4/v0.5
            "--safe-render" | "--grid-tables" => {}
            s if s.starts_with('-') => {
                return Err(format!("Opción desconocida: {s} (usa --help)"));
            }
            path => {
                if opts.file.is_none() {
                    opts.file = Some(PathBuf::from(path));
                } else {
                    // A-18 / FR-018: no se descartan en silencio.
                    opts.extra_files.push(path.to_string());
                }
            }
        }
    }
    Ok(opts)
}

/// FR-013: `winit 0.30` solo emite eventos de arrastre en X11. `LIGHTMD_BACKEND=x11`
/// fuerza X11/XWayland (donde el arrastre funciona); el resto mantiene el backend
/// nativo (Wayland primero si está disponible).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LinuxBackendPlan {
    Native,
    ForceX11,
    ForceX11WithoutDisplay,
}

fn resolve_linux_backend(
    requested: Option<&str>,
    _has_wayland: bool,
    has_display: bool,
) -> LinuxBackendPlan {
    let requested = requested.unwrap_or("").trim().to_ascii_lowercase();
    if requested == "x11" {
        if has_display {
            LinuxBackendPlan::ForceX11
        } else {
            LinuxBackendPlan::ForceX11WithoutDisplay
        }
    } else {
        LinuxBackendPlan::Native
    }
}

#[cfg(target_os = "linux")]
fn apply_linux_backend_choice() {
    let requested = env::var("LIGHTMD_BACKEND").ok();
    let present = |name: &str| {
        env::var_os(name)
            .map(|value| !value.is_empty())
            .unwrap_or(false)
    };
    let has_wayland = present("WAYLAND_DISPLAY") || present("WAYLAND_SOCKET");
    let has_display = present("DISPLAY");

    match resolve_linux_backend(requested.as_deref(), has_wayland, has_display) {
        LinuxBackendPlan::ForceX11 => {
            // winit elige Wayland si WAYLAND_DISPLAY/WAYLAND_SOCKET existen
            // (winit-0.30.13/src/platform_impl/linux/mod.rs::L734-L753); retirarlos
            // de nuestro entorno hace que use DISPLAY (X11/XWayland).
            env::remove_var("WAYLAND_DISPLAY");
            env::remove_var("WAYLAND_SOCKET");
            let _ = diagnostics::append_entry(
                "backend: X11 forzado por LIGHTMD_BACKEND=x11 (arrastre de ficheros disponible)",
            );
        }
        LinuxBackendPlan::ForceX11WithoutDisplay => {
            eprintln!(
                "lightmd: LIGHTMD_BACKEND=x11 requiere DISPLAY (X11/XWayland); \
                 se mantiene el backend nativo"
            );
            let _ = diagnostics::append_entry(
                "backend: LIGHTMD_BACKEND=x11 ignorado por falta de DISPLAY",
            );
        }
        LinuxBackendPlan::Native => {
            if has_wayland {
                let _ = diagnostics::append_entry(
                    "backend: Wayland nativo (winit 0.30 no entrega arrastre; \
                     usa LIGHTMD_BACKEND=x11)",
                );
            }
        }
    }
}

#[cfg(not(target_os = "linux"))]
fn apply_linux_backend_choice() {}

/// Título inicial de la ventana con la versión (FR-014 / SC-006).
fn initial_window_title(version: &str) -> String {
    format!("{APP_NAME} {version}")
}

fn print_help() {
    println!(
        "lightmd {VERSION}
Visor Markdown ultraligero y nativo en Rust (egui/eframe).

USO:
    lightmd [OPCIONES] [ARCHIVO]

ARGUMENTOS:
    [ARCHIVO]          Archivo Markdown o texto a abrir (opcional)

OPCIONES:
    -V, --version      Mostrar la versión y salir
        --diagnose     Mostrar información de diagnóstico del sistema y salir
        --debug        Registrar métricas de render en el log de diagnóstico
        --watch        Activar la recarga automática al cambiar el fichero
    -h, --help         Mostrar esta ayuda y salir"
    );
}

fn main() -> ExitCode {
    let raw_args: Vec<String> = env::args().skip(1).collect();
    let opts = match parse_cli_args(&raw_args) {
        Ok(o) => o,
        Err(err) => {
            eprintln!("error: {err}");
            return ExitCode::from(2);
        }
    };

    if opts.show_help {
        print_help();
        return ExitCode::SUCCESS;
    }

    if opts.show_version {
        println!("lightmd {VERSION}");
        return ExitCode::SUCCESS;
    }

    if opts.show_diagnose {
        println!("{}", diagnostics::system_report(VERSION));
        return ExitCode::SUCCESS;
    }

    // A-18 / FR-018: aviso (sin cambiar el código de salida) cuando se
    // recibieron rutas posicionales además de la primera.
    if !opts.extra_files.is_empty() {
        eprintln!(
            "lightmd: solo se admite un archivo a la vez; se ignoran: {}",
            opts.extra_files.join(" ")
        );
    }

    // FR-013: en Wayland nativo winit 0.30 no entrega ficheros arrastrados; el
    // usuario puede forzar X11/XWayland con LIGHTMD_BACKEND=x11.
    apply_linux_backend_choice();

    let mut viewport = egui::ViewportBuilder::default()
        .with_title(initial_window_title(VERSION))
        .with_app_id(APP_ID)
        .with_inner_size([DEFAULT_WIDTH, DEFAULT_HEIGHT])
        .with_min_inner_size([650.0, 450.0]);

    if let Some(icon) = load_app_icon() {
        viewport = viewport.with_icon(icon);
    }

    let native_options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    let initial_file = opts.file;
    let debug = opts.debug;
    let watch = opts.watch;

    match eframe::run_native(
        APP_NAME,
        native_options,
        Box::new(move |cc| {
            Ok(Box::new(MarkdownViewerApp::new(
                cc,
                initial_file,
                None,
                debug,
                watch,
            )))
        }),
    ) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            let _ = diagnostics::append_entry(&format!("Fallo al iniciar eframe: {err}"));
            eprintln!("Error al iniciar {APP_NAME}: {err}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cli_version_flag() {
        let opts = parse_cli_args(&["--version".to_string()]).unwrap();
        assert!(opts.show_version);
    }

    #[test]
    fn test_cli_diagnose_and_file() {
        let opts = parse_cli_args(&["--debug".to_string(), "README.md".to_string()]).unwrap();
        assert!(opts.debug);
        assert_eq!(opts.file, Some(PathBuf::from("README.md")));
        assert!(opts.extra_files.is_empty());
    }

    #[test]
    fn test_cli_watch_flag() {
        // US3-AC5 / contracts/cli.md: `--watch` sin fichero se acepta sin error
        // y se aplica al primer fichero que se abra.
        let opts = parse_cli_args(&["--watch".to_string()]).unwrap();
        assert!(opts.watch);
        assert_eq!(opts.file, None);

        let opts = parse_cli_args(&["--watch".to_string(), "ruta.md".to_string()]).unwrap();
        assert!(opts.watch);
        assert_eq!(opts.file, Some(PathBuf::from("ruta.md")));
    }

    #[test]
    fn test_cli_extra_positional_files_are_collected() {
        // A-18 / FR-018: la primera ruta abre; el resto se conserva para el
        // aviso en `stderr` en lugar de descartarse en silencio.
        let opts =
            parse_cli_args(&["a.md".to_string(), "b.md".to_string(), "c.md".to_string()]).unwrap();
        assert_eq!(opts.file, Some(PathBuf::from("a.md")));
        assert_eq!(
            opts.extra_files,
            vec!["b.md".to_string(), "c.md".to_string()]
        );
    }

    #[test]
    fn test_cli_unknown_flag_errors() {
        assert!(parse_cli_args(&["--no-existe".to_string()]).is_err());
    }

    #[test]
    fn test_resolve_linux_backend_defaults_to_native() {
        assert_eq!(
            resolve_linux_backend(None, true, true),
            LinuxBackendPlan::Native
        );
        assert_eq!(
            resolve_linux_backend(Some(""), true, true),
            LinuxBackendPlan::Native
        );
        assert_eq!(
            resolve_linux_backend(Some("wayland"), true, true),
            LinuxBackendPlan::Native
        );
        assert_eq!(
            resolve_linux_backend(Some("desconocido"), true, true),
            LinuxBackendPlan::Native
        );
    }

    #[test]
    fn test_resolve_linux_backend_forces_x11_when_requested() {
        assert_eq!(
            resolve_linux_backend(Some("x11"), true, true),
            LinuxBackendPlan::ForceX11
        );
        assert_eq!(
            resolve_linux_backend(Some(" X11 "), false, true),
            LinuxBackendPlan::ForceX11
        );
        // Sin DISPLAY no hay X11/XWayland al que saltar.
        assert_eq!(
            resolve_linux_backend(Some("x11"), true, false),
            LinuxBackendPlan::ForceX11WithoutDisplay
        );
    }
}
