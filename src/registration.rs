//! Registro de LightMD como visor por defecto de `.md` en Linux y Windows.
//!
//! Toda la planificación es pura (sin tocar el sistema anfitrión) para poder
//! probarla *headless*; el ejecutor aplica los planes con `std::fs` y las
//! utilidades nativas (`xdg-mime`, `update-desktop-database`, `reg.exe`) sin
//! añadir dependencias externas (Principio IV).

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::diagnostics;

pub const DESKTOP_FILE_NAME: &str = "lightmd.desktop";
/// Identificador de ventana (Wayland `app_id`; X11 `WM_CLASS` por binario).
/// DEBE coincidir con el nombre base de `DESKTOP_FILE_NAME` para que el
/// compositor asocie el icono (feature `010`, `data-model.md`:
/// `EstadoIconoVentana.app_id`, V15).
pub const APP_ID: &str = "lightmd";
pub const MANAGED_MARKER: &str = "X-LightMD-Managed=true";
pub const WINDOWS_PROG_ID: &str = "LightMD.Markdown";
const WINDOWS_CLASSES: &str = "HKCU\\Software\\Classes";
const WINDOWS_CAPABILITIES: &str = "HKCU\\Software\\LightMD\\Capabilities";

/// FR-007: estado observable de la asociación `.md` con LightMD.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegistrationState {
    Registered,
    NotRegistered,
    Unknown,
}

/// FR-008..FR-012: operación declarativa de un plan de registro.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegAction {
    EnsureDir {
        path: PathBuf,
    },
    WriteFile {
        path: PathBuf,
        bytes: Vec<u8>,
    },
    UpdateFile {
        path: PathBuf,
        content: String,
    },
    RunCommand {
        program: String,
        args: Vec<String>,
        best_effort: bool,
    },
    RegAdd {
        key: String,
        value_name: Option<String>,
        value_type: &'static str,
        data: String,
    },
    RegDeleteValue {
        key: String,
        value_name: Option<String>,
    },
    RegDeleteKey {
        key: String,
    },
}

/// FR-011: feedback que la UI muestra en la barra de estado o en un modal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegistrationFeedback {
    StatusMessage(String),
    InfoModal { title: String, message: String },
}

/// Resultado puro de planificar «Registrar».
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegisterPlanOutcome {
    Ready {
        actions: Vec<RegAction>,
        feedback: RegistrationFeedback,
    },
    NeedsConfirmation {
        current_default: String,
        actions_on_confirm: Vec<RegAction>,
    },
    RefusedForeignDesktop {
        path: PathBuf,
    },
}

/// Resultado puro de planificar «Anular Registro».
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnregisterPlanOutcome {
    NothingToDo,
    Ready {
        actions: Vec<RegAction>,
        summary: String,
    },
}

/// Confirmación pendiente cuando otra aplicación posee `text/markdown` en Linux.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingLinuxConfirm {
    pub current_default: String,
    pub actions: Vec<RegAction>,
}

// ---------------------------------------------------------------------------
// Rutas estándar
// ---------------------------------------------------------------------------

fn home_dir() -> PathBuf {
    env::var_os("HOME")
        .or_else(|| env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn data_home() -> PathBuf {
    env::var_os("XDG_DATA_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home_dir().join(".local").join("share"))
}

pub fn config_home() -> PathBuf {
    env::var_os("XDG_CONFIG_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home_dir().join(".config"))
}

pub fn applications_dir() -> PathBuf {
    data_home().join("applications")
}

pub fn icon_path() -> PathBuf {
    data_home()
        .join("icons")
        .join("hicolor")
        .join("256x256")
        .join("apps")
        .join("lightmd.png")
}

pub fn mimeapps_path() -> PathBuf {
    config_home().join("mimeapps.list")
}

// ---------------------------------------------------------------------------
// Helpers puros de Linux
// ---------------------------------------------------------------------------

fn desktop_exec_quote(path: &Path) -> String {
    let value = path.to_string_lossy();
    if value
        .chars()
        .any(|c| c.is_whitespace() || matches!(c, '"' | '\\' | '$' | '`'))
    {
        let escaped = value
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('$', "\\$")
            .replace('`', "\\`");
        format!("\"{escaped}\"")
    } else {
        value.into_owned()
    }
}

/// FR-008: entrada `.desktop` con la ruta absoluta del ejecutable actual.
pub fn desktop_entry_for(exe: &Path) -> String {
    format!(
        "[Desktop Entry]\n\
         Name=LightMD Viewer\n\
         Comment=Visor Markdown ultraligero en Rust\n\
         Exec={} %f\n\
         Icon=lightmd\n\
         Terminal=false\n\
         Type=Application\n\
         MimeType=text/markdown;text/x-markdown;\n\
         StartupWMClass={APP_ID}\n\
         StartupNotify=true\n\
         Categories=Office;Utility;Viewer;\n\
         Keywords=markdown;md;text;viewer;\n\
         {MANAGED_MARKER}\n",
        desktop_exec_quote(exe)
    )
}

fn exec_line_is_lightmd(line: &str) -> bool {
    let Some(rest) = line.trim().strip_prefix("Exec=") else {
        return false;
    };
    let rest = rest.trim();
    let program = if let Some(after_quote) = rest.strip_prefix('"') {
        after_quote.split('"').next().unwrap_or("")
    } else {
        rest.split_whitespace().next().unwrap_or("")
    };
    let file_name = Path::new(program)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(program);
    let file_name = file_name
        .strip_suffix(".exe")
        .or_else(|| file_name.strip_suffix(".EXE"))
        .unwrap_or(file_name);
    file_name.eq_ignore_ascii_case("lightmd")
}

/// FR-008: el `.desktop` es propio si lleva la marca o su `Exec` es LightMD.
pub fn is_lightmd_owned_desktop(content: &str) -> bool {
    content.lines().any(|line| line.trim() == MANAGED_MARKER)
        || content
            .lines()
            .any(|line| line.trim_start().starts_with("Exec=") && exec_line_is_lightmd(line))
}

/// FR-010: retira únicamente las entradas de LightMD de `mimeapps.list`.
///
/// Devuelve el contenido nuevo y si hubo cambios. El resto de líneas, sus
/// comentarios y sus saltos de línea (`\n` / `\r\n`) quedan **idénticos byte a
/// byte** (Principio V).
pub fn mimeapps_without_lightmd(content: &str) -> (String, bool) {
    let mut out = String::with_capacity(content.len());
    let mut changed = false;

    for raw in content.split_inclusive('\n') {
        let (body, ending) = if let Some(body) = raw.strip_suffix("\r\n") {
            (body, "\r\n")
        } else if let Some(body) = raw.strip_suffix('\n') {
            (body, "\n")
        } else {
            (raw, "")
        };

        let mut prefix = None;
        for candidate in ["text/markdown=", "text/x-markdown="] {
            if body.starts_with(candidate) {
                prefix = Some(candidate);
                break;
            }
        }
        let Some(prefix) = prefix else {
            out.push_str(raw);
            continue;
        };

        let value = &body[prefix.len()..];
        if !value
            .split(';')
            .any(|token| token.trim() == DESKTOP_FILE_NAME)
        {
            out.push_str(raw);
            continue;
        }

        changed = true;
        let had_trailing_semicolon = value.ends_with(';');
        let kept: Vec<&str> = value
            .split(';')
            .filter(|token| {
                let token = token.trim();
                !token.is_empty() && token != DESKTOP_FILE_NAME
            })
            .collect();
        if kept.is_empty() {
            // La línea contenía únicamente LightMD: se elimina completa.
            continue;
        }
        let mut rebuilt = String::from(prefix);
        rebuilt.push_str(&kept.join(";"));
        if had_trailing_semicolon {
            rebuilt.push(';');
        }
        out.push_str(&rebuilt);
        out.push_str(ending);
    }

    (out, changed)
}

/// FR-008: plan Linux de «Registrar».
///
/// `existing_desktop` es el contenido actual de `lightmd.desktop` (o `None` si
/// no existe). Un `.desktop` ajeno nunca se sobrescribe (Q2: A). Si
/// `current_default` pertenece a otra aplicación se devuelve
/// `NeedsConfirmation` (Q1: C).
pub fn plan_linux_register(
    exe: &Path,
    apps_dir: &Path,
    icon: &Path,
    existing_desktop: Option<&str>,
    icon_exists: bool,
    current_default: &str,
) -> RegisterPlanOutcome {
    let desktop = apps_dir.join(DESKTOP_FILE_NAME);
    if let Some(content) = existing_desktop {
        if !is_lightmd_owned_desktop(content) {
            return RegisterPlanOutcome::RefusedForeignDesktop { path: desktop };
        }
    }

    let mut actions = vec![
        RegAction::EnsureDir {
            path: apps_dir.to_path_buf(),
        },
        RegAction::WriteFile {
            path: desktop,
            bytes: desktop_entry_for(exe).into_bytes(),
        },
    ];

    if !icon_exists {
        if let Some(parent) = icon.parent() {
            actions.push(RegAction::EnsureDir {
                path: parent.to_path_buf(),
            });
        }
        actions.push(RegAction::WriteFile {
            path: icon.to_path_buf(),
            bytes: crate::viewer::app_icon_png_bytes().to_vec(),
        });
    }

    actions.extend(linux_mime_actions(apps_dir));

    let owner = current_default.trim();
    let foreign_owner = !owner.is_empty() && !owner.eq_ignore_ascii_case(DESKTOP_FILE_NAME);
    if foreign_owner {
        RegisterPlanOutcome::NeedsConfirmation {
            current_default: owner.to_string(),
            actions_on_confirm: actions,
        }
    } else {
        RegisterPlanOutcome::Ready {
            actions,
            feedback: RegistrationFeedback::StatusMessage(
                "LightMD registrado para abrir archivos .md".to_string(),
            ),
        }
    }
}

fn linux_mime_actions(apps_dir: &Path) -> Vec<RegAction> {
    vec![
        RegAction::RunCommand {
            program: "xdg-mime".to_string(),
            args: vec![
                "default".to_string(),
                DESKTOP_FILE_NAME.to_string(),
                "text/markdown".to_string(),
            ],
            best_effort: false,
        },
        // `text/x-markdown` es habitual pero no universal: si el escritorio no
        // lo conoce, el fallo no invalida el registro principal.
        RegAction::RunCommand {
            program: "xdg-mime".to_string(),
            args: vec![
                "default".to_string(),
                DESKTOP_FILE_NAME.to_string(),
                "text/x-markdown".to_string(),
            ],
            best_effort: true,
        },
        RegAction::RunCommand {
            program: "update-desktop-database".to_string(),
            args: vec![apps_dir.to_string_lossy().into_owned()],
            best_effort: true,
        },
    ]
}

/// FR-010: plan Linux de «Anular Registro» (nunca borra `.desktop` ni icono).
pub fn plan_linux_unregister(
    mimeapps: &Path,
    mimeapps_content: Option<&str>,
) -> UnregisterPlanOutcome {
    let Some(content) = mimeapps_content else {
        return UnregisterPlanOutcome::NothingToDo;
    };
    let (new_content, changed) = mimeapps_without_lightmd(content);
    if !changed {
        return UnregisterPlanOutcome::NothingToDo;
    }
    UnregisterPlanOutcome::Ready {
        actions: vec![RegAction::UpdateFile {
            path: mimeapps.to_path_buf(),
            content: new_content,
        }],
        summary: "Registro de LightMD anulado para archivos .md".to_string(),
    }
}

// ---------------------------------------------------------------------------
// Helpers puros de Windows
// ---------------------------------------------------------------------------

fn classes_key(suffix: &str) -> String {
    format!("{WINDOWS_CLASSES}\\{suffix}")
}

fn reg_add(key: String, value_name: Option<&str>, data: &str) -> RegAction {
    RegAction::RegAdd {
        key,
        value_name: value_name.map(ToString::to_string),
        value_type: "REG_SZ",
        data: data.to_string(),
    }
}

/// FR-009: plan Windows de «Registrar» (sólo `HKCU`, sin administrador).
///
/// Si `.md` pertenece a otra aplicación (`current_md_default` o `UserChoice`),
/// el plan no toca el valor por defecto y devuelve instrucciones de
/// Configuración en un modal (Q3: A).
pub fn plan_windows_register(
    exe: &Path,
    current_md_default: Option<&str>,
    user_choice: Option<&str>,
) -> RegisterPlanOutcome {
    let exe = exe.to_string_lossy();
    let mut actions = vec![
        reg_add(
            classes_key(WINDOWS_PROG_ID),
            None,
            "Documento Markdown (LightMD)",
        ),
        reg_add(
            classes_key(&format!("{WINDOWS_PROG_ID}\\DefaultIcon")),
            None,
            &format!("\"{exe}\",0"),
        ),
        reg_add(
            classes_key(&format!("{WINDOWS_PROG_ID}\\shell\\open\\command")),
            None,
            &format!("\"{exe}\" \"%1\""),
        ),
        reg_add(
            classes_key(".md\\OpenWithProgids"),
            Some(WINDOWS_PROG_ID),
            "",
        ),
        reg_add(WINDOWS_CAPABILITIES.to_string(), Some("ApplicationName"), "LightMD Viewer"),
        reg_add(
            WINDOWS_CAPABILITIES.to_string(),
            Some("ApplicationDescription"),
            "Visor Markdown ultraligero en Rust",
        ),
        reg_add(
            format!("{WINDOWS_CAPABILITIES}\\FileAssociations"),
            Some(".md"),
            WINDOWS_PROG_ID,
        ),
        reg_add(
            "HKCU\\Software\\RegisteredApplications".to_string(),
            Some("LightMD"),
            "Software\\LightMD\\Capabilities",
        ),
    ];

    let md = current_md_default.unwrap_or("").trim();
    let choice = user_choice.unwrap_or("").trim();
    let foreign = (!md.is_empty() && !md.eq_ignore_ascii_case(WINDOWS_PROG_ID))
        || (!choice.is_empty() && !choice.eq_ignore_ascii_case(WINDOWS_PROG_ID));

    if foreign {
        RegisterPlanOutcome::Ready {
            actions,
            feedback: RegistrationFeedback::InfoModal {
                title: "Asociación de Windows".to_string(),
                message: "LightMD ya está disponible en «Abrir con» y en \
                          «Aplicaciones predeterminadas». Otra aplicación posee \
                          actualmente la asociación de .md y se ha respetado. \
                          Para usar LightMD, abre Configuración → Aplicaciones → \
                          Aplicaciones predeterminadas → .md y elige LightMD Viewer."
                    .to_string(),
            },
        }
    } else {
        actions.push(reg_add(classes_key(".md"), None, WINDOWS_PROG_ID));
        RegisterPlanOutcome::Ready {
            actions,
            feedback: RegistrationFeedback::StatusMessage(
                "LightMD registrado para abrir archivos .md".to_string(),
            ),
        }
    }
}

/// FR-010: plan Windows de «Anular Registro» (sólo claves propias).
pub fn plan_windows_unregister(
    current_md_default: Option<&str>,
    progid_exists: bool,
) -> UnregisterPlanOutcome {
    let md = current_md_default.unwrap_or("").trim();
    let md_is_ours = md.eq_ignore_ascii_case(WINDOWS_PROG_ID);
    if !progid_exists && !md_is_ours {
        return UnregisterPlanOutcome::NothingToDo;
    }

    let mut actions = vec![
        RegAction::RegDeleteValue {
            key: classes_key(".md\\OpenWithProgids"),
            value_name: Some(WINDOWS_PROG_ID.to_string()),
        },
        RegAction::RegDeleteKey {
            key: classes_key(WINDOWS_PROG_ID),
        },
        RegAction::RegDeleteKey {
            key: "HKCU\\Software\\LightMD".to_string(),
        },
        RegAction::RegDeleteValue {
            key: "HKCU\\Software\\RegisteredApplications".to_string(),
            value_name: Some("LightMD".to_string()),
        },
    ];
    if md_is_ours {
        actions.push(RegAction::RegDeleteValue {
            key: classes_key(".md"),
            value_name: None,
        });
    }

    UnregisterPlanOutcome::Ready {
        actions,
        summary: "Registro de LightMD anulado para archivos .md".to_string(),
    }
}

// ---------------------------------------------------------------------------
// Detección y ejecución (dependientes del sistema)
// ---------------------------------------------------------------------------

fn run_command(program: &str, args: &[String]) -> Result<std::process::Output, String> {
    let mut command = Command::new(program);
    command.args(args);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: nunca abrir una consola desde la app GUI.
        command.creation_flags(0x0800_0000);
    }
    command
        .output()
        .map_err(|err| format!("No se pudo ejecutar {program}: {err}"))
}

fn run_capture(program: &str, args: &[String]) -> Result<String, String> {
    let output = run_command(program, args)?;
    if !output.status.success() {
        return Err(format!(
            "{program} terminó con estado {}",
            output.status
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// FR-007: consulta perezosa del estado actual de la asociación `.md`.
#[cfg(target_os = "linux")]
pub fn query_registration_state() -> RegistrationState {
    let args = vec![
        "query".to_string(),
        "default".to_string(),
        "text/markdown".to_string(),
    ];
    match run_capture("xdg-mime", &args) {
        Ok(output) if output.trim() == DESKTOP_FILE_NAME => RegistrationState::Registered,
        Ok(_) => RegistrationState::NotRegistered,
        Err(_) => RegistrationState::Unknown,
    }
}

#[cfg(target_os = "windows")]
fn parse_reg_output_value(output: &str) -> Option<String> {
    for line in output.lines() {
        let trimmed = line.trim();
        if let Some(pos) = trimmed.find("REG_SZ") {
            let value = trimmed[pos + "REG_SZ".len()..].trim();
            if !value.is_empty() {
                return Some(value.to_string());
            }
        }
    }
    None
}

#[cfg(target_os = "windows")]
fn query_reg_value(key: &str, value_name: Option<&str>) -> Option<String> {
    let mut args = vec!["query".to_string(), key.to_string()];
    match value_name {
        Some(name) => {
            args.push("/v".to_string());
            args.push(name.to_string());
        }
        None => args.push("/ve".to_string()),
    }
    run_capture("reg.exe", &args)
        .ok()
        .and_then(|output| parse_reg_output_value(&output))
}

#[cfg(target_os = "windows")]
fn query_windows_md_default() -> Option<String> {
    query_reg_value(&classes_key(".md"), None)
}

#[cfg(target_os = "windows")]
fn query_windows_user_choice() -> Option<String> {
    query_reg_value(
        "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\FileExts\\.md\\UserChoice",
        Some("ProgId"),
    )
}

#[cfg(target_os = "windows")]
pub fn query_registration_state() -> RegistrationState {
    let md = query_windows_md_default();
    let choice = query_windows_user_choice();
    let ours = |value: &str| value.eq_ignore_ascii_case(WINDOWS_PROG_ID);
    match (md, choice) {
        (Some(md), _) if ours(&md) => RegistrationState::Registered,
        (_, Some(choice)) if ours(&choice) => RegistrationState::Registered,
        (Some(_), Some(_)) => RegistrationState::NotRegistered,
        _ => RegistrationState::Unknown,
    }
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
pub fn query_registration_state() -> RegistrationState {
    RegistrationState::Unknown
}

/// FR-008: lee el entorno y devuelve el plan Linux/Windows de «Registrar».
pub fn prepare_register() -> Result<RegisterPlanOutcome, String> {
    let exe = env::current_exe()
        .map_err(|err| format!("No se pudo determinar la ruta del ejecutable: {err}"))?;

    #[cfg(target_os = "linux")]
    {
        let desktop = applications_dir().join(DESKTOP_FILE_NAME);
        let existing = match fs::read_to_string(&desktop) {
            Ok(content) => Some(content),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
            Err(err) => {
                return Err(format!("No se pudo leer {}: {err}", desktop.display()))
            }
        };
        let args = vec![
            "query".to_string(),
            "default".to_string(),
            "text/markdown".to_string(),
        ];
        let current_default = run_capture("xdg-mime", &args)?;
        Ok(plan_linux_register(
            &exe,
            &applications_dir(),
            &icon_path(),
            existing.as_deref(),
            icon_path().is_file(),
            current_default.trim(),
        ))
    }

    #[cfg(target_os = "windows")]
    {
        Ok(plan_windows_register(
            &exe,
            query_windows_md_default().as_deref(),
            query_windows_user_choice().as_deref(),
        ))
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        let _ = exe;
        Err("El registro automático solo está disponible en Linux y Windows".to_string())
    }
}

/// FR-010: lee el entorno y devuelve el plan Linux/Windows de anulación.
pub fn prepare_unregister() -> Result<UnregisterPlanOutcome, String> {
    #[cfg(target_os = "linux")]
    {
        let path = mimeapps_path();
        let content = match fs::read_to_string(&path) {
            Ok(content) => Some(content),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
            Err(err) => {
                return Err(format!("No se pudo leer {}: {err}", path.display()))
            }
        };
        Ok(plan_linux_unregister(&path, content.as_deref()))
    }

    #[cfg(target_os = "windows")]
    {
        if !env::consts::OS.eq_ignore_ascii_case("windows") {
            return Err("El registro automático solo está disponible en Linux y Windows"
                .to_string());
        }
        let progid_exists = run_capture(
            "reg.exe",
            &[
                "query".to_string(),
                classes_key(WINDOWS_PROG_ID),
            ],
        )
        .is_ok();
        Ok(plan_windows_unregister(
            query_windows_md_default().as_deref(),
            progid_exists,
        ))
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        Err("El registro automático solo está disponible en Linux y Windows".to_string())
    }
}

/// Ejecuta un plan de «Registrar» sin prompts interactivos (FR-011).
pub fn execute_register(actions: &[RegAction]) -> Result<(), String> {
    execute_actions(actions)
}

/// Ejecuta un plan de «Anular Registro» sin prompts interactivos (FR-011).
pub fn execute_unregister(actions: &[RegAction]) -> Result<(), String> {
    execute_actions(actions)
}

fn execute_actions(actions: &[RegAction]) -> Result<(), String> {
    for action in actions {
        match action {
            RegAction::EnsureDir { path } => {
                fs::create_dir_all(path)
                    .map_err(|err| format!("No se pudo crear {}: {err}", path.display()))?;
            }
            RegAction::WriteFile { path, bytes } => {
                if let Some(parent) = path.parent() {
                    fs::create_dir_all(parent).map_err(|err| {
                        format!("No se pudo crear {}: {err}", parent.display())
                    })?;
                }
                fs::write(path, bytes)
                    .map_err(|err| format!("No se pudo escribir {}: {err}", path.display()))?;
            }
            RegAction::UpdateFile { path, content } => {
                fs::write(path, content)
                    .map_err(|err| format!("No se pudo escribir {}: {err}", path.display()))?;
            }
            RegAction::RunCommand {
                program,
                args,
                best_effort,
            } => match run_command(program, args) {
                Ok(output) if output.status.success() => {}
                Ok(output) if *best_effort => {
                    diagnostics::append_entry(&format!(
                        "registro: {program} terminó con estado {} (ignorado)",
                        output.status
                    ));
                }
                Ok(output) => {
                    let message = format!("{program} terminó con estado {}", output.status);
                    diagnostics::append_entry(&format!("registro: {message}"));
                    return Err(message);
                }
                Err(err) if *best_effort => {
                    diagnostics::append_entry(&format!("registro: {err} (ignorado)"));
                }
                Err(err) => {
                    diagnostics::append_entry(&format!("registro: {err}"));
                    return Err(err);
                }
            },
            RegAction::RegAdd {
                key,
                value_name,
                value_type,
                data,
            } => {
                let mut args = vec!["add".to_string(), key.clone()];
                match value_name {
                    Some(name) => {
                        args.push("/v".to_string());
                        args.push(name.clone());
                    }
                    None => args.push("/ve".to_string()),
                }
                args.push("/t".to_string());
                args.push((*value_type).to_string());
                args.push("/d".to_string());
                args.push(data.clone());
                args.push("/f".to_string());
                run_reg(&args)?;
            }
            RegAction::RegDeleteValue { key, value_name } => {
                let mut args = vec!["delete".to_string(), key.clone()];
                match value_name {
                    Some(name) => {
                        args.push("/v".to_string());
                        args.push(name.clone());
                    }
                    None => args.push("/ve".to_string()),
                }
                args.push("/f".to_string());
                // Idempotencia: borrar algo que ya no existe no es un error.
                if let Err(err) = run_reg(&args) {
                    diagnostics::append_entry(&format!("registro (ignorado): {err}"));
                }
            }
            RegAction::RegDeleteKey { key } => {
                let args = vec!["delete".to_string(), key.clone(), "/f".to_string()];
                if let Err(err) = run_reg(&args) {
                    diagnostics::append_entry(&format!("registro (ignorado): {err}"));
                }
            }
        }
    }
    Ok(())
}

fn run_reg(args: &[String]) -> Result<(), String> {
    let output = run_command("reg.exe", args)?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!("reg.exe terminó con estado {}", output.status))
    }
}

// ---------------------------------------------------------------------------
// Pruebas 100 % headless (sin tocar el sistema anfitrión)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn apps() -> PathBuf {
        PathBuf::from("/tmp/lightmd-tests/applications")
    }

    fn icon() -> PathBuf {
        PathBuf::from("/tmp/lightmd-tests/icon.png")
    }

    #[test]
    fn test_desktop_entry_for_contains_exec_and_mime() {
        let entry = desktop_entry_for(Path::new("/opt/lightmd/bin/lightmd"));
        assert!(entry.starts_with("[Desktop Entry]"));
        assert!(entry.contains("Exec=/opt/lightmd/bin/lightmd %f"));
        assert!(entry.contains("MimeType=text/markdown;text/x-markdown;"));
        assert!(entry.contains(MANAGED_MARKER));
        assert!(!entry.contains("text/plain"));
    }

    #[test]
    fn test_desktop_entry_quotes_paths_with_spaces() {
        let entry = desktop_entry_for(Path::new("/opt/my apps/lightmd"));
        assert!(entry.contains("Exec=\"/opt/my apps/lightmd\" %f"));
    }

    #[test]
    fn test_desktop_ownership() {
        assert!(is_lightmd_owned_desktop(MANAGED_MARKER));
        assert!(is_lightmd_owned_desktop("[Desktop Entry]\nExec=lightmd %f"));
        assert!(is_lightmd_owned_desktop(
            "[Desktop Entry]\nExec=/home/u/.local/bin/lightmd %f"
        ));
        assert!(is_lightmd_owned_desktop(
            "[Desktop Entry]\nExec=\"/opt/lightmd\" %f"
        ));
        assert!(!is_lightmd_owned_desktop("[Desktop Entry]\nExec=firefox %u"));
        assert!(!is_lightmd_owned_desktop(""));
    }

    #[test]
    fn test_mimeapps_removes_only_lightmd_and_preserves_the_rest() {
        let input = "[Default Applications]\n\
                     text/markdown=lightmd.desktop;other.desktop;\n\
                     text/plain=gedit.desktop\n\
                     text/x-markdown=lightmd.desktop\n";
        let (out, changed) = mimeapps_without_lightmd(input);
        assert!(changed);
        assert_eq!(
            out,
            "[Default Applications]\n\
             text/markdown=other.desktop;\n\
             text/plain=gedit.desktop\n"
        );
    }

    #[test]
    fn test_mimeapps_preserves_crlf_and_untouched_bytes() {
        let input = "text/markdown=lightmd.desktop;other.desktop;\r\ntext/plain=x.desktop\r\n";
        let (out, changed) = mimeapps_without_lightmd(input);
        assert!(changed);
        assert_eq!(out, "text/markdown=other.desktop;\r\ntext/plain=x.desktop\r\n");
    }

    #[test]
    fn test_mimeapps_without_lightmd_is_byte_identical_when_no_match() {
        let input = "[Default Applications]\ntext/markdown=other.desktop\ntext/plain=x\n";
        let (out, changed) = mimeapps_without_lightmd(input);
        assert!(!changed);
        assert_eq!(out, input);
    }

    #[test]
    fn test_plan_linux_register_ready() {
        let outcome = plan_linux_register(
            Path::new("/opt/lightmd"),
            &apps(),
            &icon(),
            None,
            false,
            "",
        );
        let RegisterPlanOutcome::Ready { actions, feedback } = outcome else {
            panic!("se esperaba Ready");
        };
        assert!(matches!(
            feedback,
            RegistrationFeedback::StatusMessage(ref message) if message.contains("registrado")
        ));
        assert!(actions.iter().any(|action| matches!(
            action,
            RegAction::WriteFile { path, .. } if path == &apps().join(DESKTOP_FILE_NAME)
        )));
        assert!(actions.iter().any(|action| matches!(
            action,
            RegAction::WriteFile { path, .. } if path == &icon()
        )));
        assert!(actions.iter().any(|action| matches!(
            action,
            RegAction::RunCommand { program, best_effort: false, .. } if program == "xdg-mime"
        )));
    }

    #[test]
    fn test_plan_linux_register_needs_confirmation_for_foreign_default() {
        let outcome = plan_linux_register(
            Path::new("/opt/lightmd"),
            &apps(),
            &icon(),
            None,
            true,
            "firefox.desktop",
        );
        match outcome {
            RegisterPlanOutcome::NeedsConfirmation {
                current_default,
                actions_on_confirm,
            } => {
                assert_eq!(current_default, "firefox.desktop");
                assert!(!actions_on_confirm.is_empty());
            }
            other => panic!("se esperaba NeedsConfirmation, llegó {other:?}"),
        }
    }

    #[test]
    fn test_plan_linux_register_refuses_foreign_desktop() {
        let outcome = plan_linux_register(
            Path::new("/opt/lightmd"),
            &apps(),
            &icon(),
            Some("[Desktop Entry]\nExec=other-app %f\n"),
            true,
            "",
        );
        assert_eq!(
            outcome,
            RegisterPlanOutcome::RefusedForeignDesktop {
                path: apps().join(DESKTOP_FILE_NAME)
            }
        );
    }

    #[test]
    fn test_plan_linux_register_updates_owned_desktop_idempotently() {
        let owned = "[Desktop Entry]\nExec=lightmd %f\n";
        let outcome = plan_linux_register(
            Path::new("/opt/lightmd"),
            &apps(),
            &icon(),
            Some(owned),
            true,
            DESKTOP_FILE_NAME,
        );
        let RegisterPlanOutcome::Ready { actions, .. } = outcome else {
            panic!("se esperaba Ready");
        };
        assert!(actions.iter().any(|action| matches!(
            action,
            RegAction::WriteFile { path, .. } if path == &apps().join(DESKTOP_FILE_NAME)
        )));
    }

    #[test]
    fn test_plan_linux_unregister() {
        let path = PathBuf::from("/tmp/mimeapps.list");
        assert_eq!(
            plan_linux_unregister(&path, None),
            UnregisterPlanOutcome::NothingToDo
        );
        assert_eq!(
            plan_linux_unregister(&path, Some("text/plain=x\n")),
            UnregisterPlanOutcome::NothingToDo
        );
        let outcome = plan_linux_unregister(
            &path,
            Some("text/markdown=lightmd.desktop;other.desktop;\n"),
        );
        match outcome {
            UnregisterPlanOutcome::Ready { actions, summary } => {
                assert!(summary.contains("anulado"));
                assert_eq!(
                    actions,
                    vec![RegAction::UpdateFile {
                        path,
                        content: "text/markdown=other.desktop;\n".to_string()
                    }]
                );
            }
            other => panic!("se esperaba Ready, llegó {other:?}"),
        }
    }

    #[test]
    fn test_plan_windows_register_claims_free_extension() {
        let outcome =
            plan_windows_register(Path::new("C:\\LightMD\\lightmd.exe"), None, None);
        let RegisterPlanOutcome::Ready { actions, feedback } = outcome else {
            panic!("se esperaba Ready");
        };
        assert!(matches!(feedback, RegistrationFeedback::StatusMessage(_)));
        assert!(actions.iter().any(|action| matches!(
            action,
            RegAction::RegAdd { key, value_name: Some(name), .. }
                if key == &classes_key(".md\\OpenWithProgids") && name == WINDOWS_PROG_ID
        )));
        assert!(actions.iter().any(|action| matches!(
            action,
            RegAction::RegAdd { key, value_name: None, .. } if key == &classes_key(".md")
        )));
        assert!(actions.iter().any(|action| matches!(
            action,
            RegAction::RegAdd { key, value_name: Some(name), .. }
                if key == WINDOWS_CAPABILITIES && name == "ApplicationName"
        )));
    }

    #[test]
    fn test_plan_windows_register_respects_foreign_default() {
        let outcome = plan_windows_register(
            Path::new("C:\\LightMD\\lightmd.exe"),
            Some("Word.Document"),
            Some("Word.Document"),
        );
        let RegisterPlanOutcome::Ready { actions, feedback } = outcome else {
            panic!("se esperaba Ready");
        };
        assert!(matches!(feedback, RegistrationFeedback::InfoModal { .. }));
        assert!(!actions.iter().any(|action| matches!(
            action,
            RegAction::RegAdd { key, value_name: None, .. } if key == &classes_key(".md")
        )));
        // Aun así se ofrece en «Abrir con».
        assert!(actions.iter().any(|action| matches!(
            action,
            RegAction::RegAdd { key, .. } if key == &classes_key(".md\\OpenWithProgids")
        )));
    }

    #[test]
    fn test_plan_windows_unregister_is_idempotent_and_scoped() {
        assert_eq!(
            plan_windows_unregister(None, false),
            UnregisterPlanOutcome::NothingToDo
        );

        let outcome = plan_windows_unregister(Some(WINDOWS_PROG_ID), true);
        let UnregisterPlanOutcome::Ready { actions, .. } = outcome else {
            panic!("se esperaba Ready");
        };
        assert!(actions.iter().any(|action| matches!(
            action,
            RegAction::RegDeleteValue { key, value_name: None } if key == &classes_key(".md")
        )));
        assert!(actions.iter().any(|action| matches!(
            action,
            RegAction::RegDeleteKey { key } if key == &classes_key(WINDOWS_PROG_ID)
        )));

        let outcome = plan_windows_unregister(Some("Word.Document"), true);
        let UnregisterPlanOutcome::Ready { actions, .. } = outcome else {
            panic!("se esperaba Ready");
        };
        assert!(!actions.iter().any(|action| matches!(
            action,
            RegAction::RegDeleteValue { key, value_name: None } if key == &classes_key(".md")
        )));
    }

    #[test]
    fn test_desktop_entry_matches_app_id() {
        // Feature `010` / V15: `StartupWMClass` coincide con `APP_ID` y con el
        // nombre base de `DESKTOP_FILE_NAME`, para que el compositor asocie el
        // icono de la ventana con el `.desktop` instalado (A-52).
        let stem = Path::new(DESKTOP_FILE_NAME)
            .file_stem()
            .expect("nombre base del .desktop")
            .to_string_lossy()
            .into_owned();
        assert_eq!(APP_ID, stem);
        let entry = desktop_entry_for(Path::new("/usr/bin/lightmd"));
        assert!(entry.contains(&format!("StartupWMClass={APP_ID}")));
        assert!(entry.contains("Icon=lightmd"));
    }
}
