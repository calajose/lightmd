use lightmd::diagnostics;
use lightmd::viewer::{
    load_app_icon, MarkdownViewerApp, APP_NAME, DEFAULT_HEIGHT, DEFAULT_WIDTH,
};
use lightmd::VERSION;
use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct CliOptions {
    pub file: Option<PathBuf>,
    pub show_version: bool,
    pub show_diagnose: bool,
    pub show_help: bool,
    pub debug: bool,
}

pub fn parse_cli_args(args: &[String]) -> Result<CliOptions, String> {
    let mut opts = CliOptions::default();
    for arg in args {
        match arg.as_str() {
            "--version" | "-V" => opts.show_version = true,
            "--diagnose" => opts.show_diagnose = true,
            "--debug" => opts.debug = true,
            "--help" | "-h" => opts.show_help = true,
            // Compatibilidad heredada con flags de v0.4/v0.5
            "--safe-render" | "--grid-tables" => {}
            s if s.starts_with('-') => {
                return Err(format!("Opción desconocida: {s} (usa --help)"));
            }
            path => {
                if opts.file.is_none() {
                    opts.file = Some(PathBuf::from(path));
                }
            }
        }
    }
    Ok(opts)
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

    let mut viewport = egui::ViewportBuilder::default()
        .with_title(APP_NAME)
        .with_app_id("Lightmd")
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

    match eframe::run_native(
        APP_NAME,
        native_options,
        Box::new(move |cc| Ok(Box::new(MarkdownViewerApp::new(cc, initial_file, None, debug)))),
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
        let opts =
            parse_cli_args(&["--debug".to_string(), "README.md".to_string()]).unwrap();
        assert!(opts.debug);
        assert_eq!(opts.file, Some(PathBuf::from("README.md")));
    }

    #[test]
    fn test_cli_unknown_flag_errors() {
        assert!(parse_cli_args(&["--no-existe".to_string()]).is_err());
    }
}
