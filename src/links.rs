//! Clasificación de destinos de enlaces (feature `011` / US1, FR-001…FR-005).
//!
//! Módulo puro sin dependencias de GUI: toda apertura de enlace en el visor
//! DEBE pasar por [`classify_link`] antes de cualquier `open::that` (SC-001).
//! Contrato: `specs/011-hardening-performance/contracts/link-action.md`.

use std::fs;
use std::path::{Path, PathBuf};

/// Resultado de clasificar el destino de un enlace (FR-001).
///
/// Reglas de validación 1–7 de `specs/011-hardening-performance/data-model.md`
/// (`LinkAction`). Las rutas van ya resueltas contra el directorio base; la
/// canonicalización para el modal se hace al mostrarlo (US1-AC7).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkAction {
    /// Fragmento `#ancla` dentro del documento actual (regla 1).
    Internal(String),
    /// Ruta local Markdown existente, con ancla opcional (regla 7a).
    OpenInViewer(PathBuf, Option<String>),
    /// URL externa de esquema permitido: `http`, `https`, `mailto` (regla 2).
    OpenExternal(String),
    /// Ruta local existente, no ejecutable y no Markdown (regla 7d).
    OpenLocal(PathBuf),
    /// Destino local ejecutable o de script: pide confirmación (regla 7c, FR-003).
    ConfirmExecutable(PathBuf),
    /// Esquema no permitido (regla 4, FR-004).
    Blocked(String),
    /// Ruta local que no existe tras resolverla (regla 7b).
    NotFound(PathBuf),
}

/// Extensiones de documento que se abren dentro del visor (regla 7a).
/// Prevalecen sobre la regla de ejecutables (edge case de la spec).
const MARKDOWN_EXTS: [&str; 5] = ["md", "markdown", "mdown", "mkd", "txt"];

/// Lista fija de extensiones ejecutables, común a todas las plataformas
/// (asunción adoptada en la spec), más el bit de ejecución en Unix (regla 7c).
const EXECUTABLE_EXTS: [&str; 15] = [
    "exe", "bat", "cmd", "com", "ps1", "vbs", "js", "wsf", "msi", "lnk", "scr", "sh", "desktop",
    "appimage", "run",
];

/// Percent-decoding con `std` (FR-005, sin dependencias nuevas).
///
/// Devuelve `None` si la secuencia decodificada no es UTF-8 válido (edge case
/// de la spec: se conserva la ruta original). Un `%` mal formado (`%G1`, `%`
/// final) se conserva literal y no provoca error.
pub fn percent_decode(input: &str) -> Option<String> {
    if !input.contains('%') {
        return Some(input.to_string());
    }
    let bytes = input.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hi = (bytes[i + 1] as char).to_digit(16);
            let lo = (bytes[i + 2] as char).to_digit(16);
            if let (Some(hi), Some(lo)) = (hi, lo) {
                out.push((hi * 16 + lo) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).ok()
}

/// Decodificación tolerante: si la secuencia decodificada no es UTF-8 se usa la
/// ruta original sin decodificar (edge case de la spec).
fn decode_lenient(input: &str) -> String {
    percent_decode(input).unwrap_or_else(|| input.to_string())
}

/// ¿El texto empieza por un esquema URI (`letras[dígitos+.-]*:`)?
///
/// Una letra seguida de `:` y `/` o `\` es una unidad de disco (`C:\...`), no un
/// esquema. Devuelve el esquema en minúsculas sin los dos puntos.
fn uri_scheme(target: &str) -> Option<String> {
    let bytes = target.as_bytes();
    if bytes.is_empty() || !bytes[0].is_ascii_alphabetic() {
        return None;
    }
    let mut i = 1;
    while i < bytes.len()
        && (bytes[i].is_ascii_alphanumeric()
            || bytes[i] == b'+'
            || bytes[i] == b'-'
            || bytes[i] == b'.')
    {
        i += 1;
    }
    if i < bytes.len() && bytes[i] == b':' {
        // Unidad de disco: `C:/` o `C:\` — es ruta local, no esquema.
        if i == 1 && bytes.len() > i + 1 && (bytes[i + 1] == b'/' || bytes[i + 1] == b'\\') {
            return None;
        }
        return Some(target[..i].to_lowercase());
    }
    None
}

/// Convierte el interior de un `file:` en ruta local (regla 3):
/// `file:///etc/hosts` → `/etc/hosts`; `file://localhost/x` → `/x`;
/// `file://servidor/recurso` → `//servidor/recurso` (recurso en red).
fn file_target_to_path(rest: &str) -> PathBuf {
    let resolved = if let Some(stripped) = rest.strip_prefix("//") {
        // `file://C:\ruta` (Windows): lo que sigue a `//` es la propia ruta
        // con unidad de disco, no un host.
        let is_drive_path = stripped.as_bytes().get(1).is_some_and(|b| *b == b':')
            && stripped.starts_with(|c: char| c.is_ascii_alphabetic());
        if is_drive_path {
            stripped.to_string()
        } else {
            let (authority, path) = match stripped.find('/') {
                Some(idx) => (&stripped[..idx], &stripped[idx..]),
                None => (stripped, ""),
            };
            if authority.is_empty() || authority.eq_ignore_ascii_case("localhost") {
                path.to_string()
            } else {
                format!("//{authority}{path}")
            }
        }
    } else {
        rest.to_string()
    };
    // `file:///C:/x` → `/C:/x`: la barra inicial no forma parte de la ruta.
    let bytes = resolved.as_bytes();
    if bytes.len() >= 3 && bytes[0] == b'/' && bytes[1].is_ascii_alphabetic() && bytes[2] == b':' {
        return PathBuf::from(&resolved[1..]);
    }
    PathBuf::from(resolved)
}

/// ¿El destino es ejecutable o script? (regla 7c: extensión de la lista fija o
/// permiso de ejecución en Unix; lista común a todas las plataformas).
fn is_executable(path: &Path) -> bool {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    if EXECUTABLE_EXTS.contains(&ext.as_str()) {
        return true;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = fs::metadata(path) {
            return meta.permissions().mode() & 0o111 != 0;
        }
    }
    #[cfg(not(unix))]
    {
        let _ = fs::metadata(path);
    }
    false
}

/// ¿El destino es un documento que abre el visor? (regla 7a).
fn is_markdown(path: &Path) -> bool {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    MARKDOWN_EXTS.contains(&ext.as_str())
}

/// Clasifica `target` relativo a `base_dir` en un [`LinkAction`] (FR-001).
///
/// Orden determinista (reglas 1–7 de `data-model.md` `LinkAction`):
/// 1. `#ancla` → `Internal` · 2. `http`/`https`/`mailto` → `OpenExternal` ·
/// 3. `file:` → ruta local · 4. otro esquema → `Blocked` ·
/// 5. percent-decoding de ruta y ancla · 6. resolución contra `base_dir` ·
/// 7. destino: Markdown / no existe / ejecutable / local.
pub fn classify_link(target: &str, base_dir: &Path) -> LinkAction {
    // Regla 1: fragmento puro (tras decodificar, el ancla puede ser literal).
    if let Some(frag) = target.strip_prefix('#') {
        return LinkAction::Internal(decode_lenient(frag));
    }

    // Reglas 2–4: esquemas.
    if let Some(scheme) = uri_scheme(target) {
        match scheme.as_str() {
            "http" | "https" | "mailto" => return LinkAction::OpenExternal(target.to_string()),
            "file" => {
                // Regla 3: `file:` es ruta local; el fragmento se separa antes
                // de reconstruir la ruta (US1-AC3 + ancla opcional).
                let rest = &target["file:".len()..];
                let (raw_path, raw_frag) = match rest.split_once('#') {
                    Some((path, frag)) => (path, Some(frag)),
                    None => (rest, None),
                };
                let anchor = raw_frag.filter(|f| !f.is_empty()).map(decode_lenient);
                return classify_local(&file_target_to_path(&decode_lenient(raw_path)), anchor);
            }
            other => return LinkAction::Blocked(other.to_string()),
        }
    }

    // Regla 5: separar ruta y ancla, y decodificar ambas (A-58).
    let (raw_path, raw_frag) = match target.split_once('#') {
        Some((path, frag)) => (path, Some(frag)),
        None => (target, None),
    };
    let path = decode_lenient(raw_path);
    let anchor = raw_frag.filter(|f| !f.is_empty()).map(decode_lenient);

    // Regla 6: ruta absoluta tal cual; relativa, contra `base_dir`.
    let resolved = {
        let p = Path::new(&path);
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            base_dir.join(p)
        }
    };
    classify_local(&resolved, anchor)
}

/// Regla 7: clasifica un destino local ya resuelto.
fn classify_local(resolved: &Path, anchor: Option<String>) -> LinkAction {
    if !resolved.exists() {
        return LinkAction::NotFound(resolved.to_path_buf());
    }
    if is_markdown(resolved) {
        // Prevalece sobre la regla de ejecutables (edge case de la spec):
        // un `.md` con permiso `+x` se abre en el visor.
        return LinkAction::OpenInViewer(resolved.to_path_buf(), anchor);
    }
    if is_executable(resolved) {
        return LinkAction::ConfirmExecutable(resolved.to_path_buf());
    }
    LinkAction::OpenLocal(resolved.to_path_buf())
}

/// ¿Termina el destino en una extensión Markdown conocida? (`FR-003` / `A-75`).
pub fn has_markdown_extension(target: &str) -> bool {
    let lower = target.to_ascii_lowercase();
    lower.ends_with(".md")
        || lower.ends_with(".markdown")
        || lower.ends_with(".mdown")
        || lower.ends_with(".mkd")
}

/// Construye el destino navegable de un *wikilink* a partir de su contenido
/// interno (sin `[[`/`]]` y sin alias): separa el ancla `#…`, añade `.md` cuando
/// falta extensión Markdown y convierte `[[#ancla]]` en un salto interno
/// (`#ancla`) del documento actual (`FR-003` / `A-75`; contrato §3.2). Función
/// pura: el resultado pasa por `classify_link` al hacer clic.
pub fn wikilink_link_target(inner: &str) -> String {
    let (raw_target, anchor) = match inner.split_once('#') {
        Some((t, a)) if !a.is_empty() => (t, Some(a)),
        Some((t, _)) => (t, None),
        None => (inner, None),
    };
    if raw_target.trim().is_empty() {
        return match anchor {
            Some(a) => format!("#{a}"),
            None => String::new(),
        };
    }
    let mut target = raw_target.to_string();
    // Un destino con esquema (`https://…`) sigue las reglas vigentes de
    // `classify_link` (FR-003): no se le añade `.md` ni se reinterpreta.
    if uri_scheme(&target).is_none() && !has_markdown_extension(&target) {
        target.push_str(".md");
    }
    if let Some(a) = anchor {
        target.push('#');
        target.push_str(a);
    }
    target
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// Directorio temporal único por test (headless, sin dependencias).
    fn temp_base(name: &str) -> PathBuf {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("lightmd_links_{name}_{n}"));
        fs::create_dir_all(&dir).expect("crear directorio temporal");
        dir
    }

    // ---------- percent_decode (T005 / contracts/link-action.md) ----------

    #[test]
    fn test_percent_decode_espacios_y_acentos() {
        assert_eq!(
            percent_decode("mi%20informe.md").as_deref(),
            Some("mi informe.md")
        );
        assert_eq!(percent_decode("secci%C3%B3n").as_deref(), Some("sección"));
    }

    #[test]
    fn test_percent_decode_mal_formado_literal_sin_panico() {
        assert_eq!(percent_decode("%G1").as_deref(), Some("%G1"));
        assert_eq!(percent_decode("abc%").as_deref(), Some("abc%"));
        assert_eq!(percent_decode("100%25").as_deref(), Some("100%"));
    }

    #[test]
    fn test_percent_decode_no_utf8_devuelve_none() {
        assert_eq!(percent_decode("%FF"), None);
        assert_eq!(percent_decode("%C3"), None);
    }

    #[test]
    fn test_percent_decode_sin_porcentaje() {
        assert_eq!(percent_decode("fichero.md").as_deref(), Some("fichero.md"));
    }

    // ---------- classify_link: variante a variante (T006 / SC-002) ----------

    #[test]
    fn test_classify_internal() {
        let base = temp_base("internal");
        assert_eq!(
            classify_link("#sección", &base),
            LinkAction::Internal("sección".to_string())
        );
    }

    #[test]
    fn test_classify_open_external() {
        let base = temp_base("external");
        assert_eq!(
            classify_link("https://example.com/x", &base),
            LinkAction::OpenExternal("https://example.com/x".to_string())
        );
        assert_eq!(
            classify_link("http://example.com", &base),
            LinkAction::OpenExternal("http://example.com".to_string())
        );
        assert_eq!(
            classify_link("mailto:a@b.c", &base),
            LinkAction::OpenExternal("mailto:a@b.c".to_string())
        );
    }

    #[test]
    fn test_classify_blocked_scheme() {
        let base = temp_base("blocked");
        assert_eq!(
            classify_link("smb://servidor/recurso", &base),
            LinkAction::Blocked("smb".to_string())
        );
        assert_eq!(
            classify_link("ms-msdt:/id x", &base),
            LinkAction::Blocked("ms-msdt".to_string())
        );
        assert_eq!(
            classify_link("javascript:alert(1)", &base),
            LinkAction::Blocked("javascript".to_string())
        );
    }

    #[test]
    fn test_classify_file_scheme_como_ruta_local() {
        // Regla 3 (US1-AC3): `file:` se trata como ruta local con las mismas
        // reglas; sobre un fichero no ejecutable → OpenLocal.
        let base = temp_base("file_scheme");
        let real = base.join("datos.pdf");
        fs::write(&real, b"x").unwrap();
        let target = format!("file://{}", real.display());
        assert_eq!(classify_link(&target, &base), LinkAction::OpenLocal(real));
    }

    #[test]
    fn test_classify_open_in_viewer_markdown() {
        let base = temp_base("viewer");
        let md = base.join("doc.md");
        fs::write(&md, b"# hola").unwrap();
        assert_eq!(
            classify_link("doc.md", &base),
            LinkAction::OpenInViewer(md, None)
        );
    }

    #[test]
    fn test_classify_confirm_executable_por_extension() {
        let base = temp_base("exec");
        let sh = base.join("script.sh");
        fs::write(&sh, b"#!/bin/sh\n").unwrap();
        assert_eq!(
            classify_link("script.sh", &base),
            LinkAction::ConfirmExecutable(sh)
        );
    }

    #[test]
    fn test_classify_confirm_executable_por_permiso_unix() {
        let base = temp_base("exec_perm");
        let tool = base.join("herramienta");
        fs::write(&tool, b"bin\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).unwrap();
            assert_eq!(
                classify_link("herramienta", &base),
                LinkAction::ConfirmExecutable(tool)
            );
        }
        #[cfg(not(unix))]
        {
            assert_eq!(
                classify_link("herramienta", &base),
                LinkAction::OpenLocal(tool)
            );
        }
    }

    #[test]
    fn test_classify_open_local_comun() {
        let base = temp_base("local");
        let pdf = base.join("datos.pdf");
        fs::write(&pdf, b"%PDF").unwrap();
        assert_eq!(
            classify_link("datos.pdf", &base),
            LinkAction::OpenLocal(pdf)
        );
    }

    #[test]
    fn test_classify_not_found() {
        let base = temp_base("notfound");
        assert_eq!(
            classify_link("no_existe.md", &base),
            LinkAction::NotFound(base.join("no_existe.md"))
        );
    }

    // ---------- Filas conflictivas y edge cases (T006) ----------

    #[test]
    fn test_classify_decodificacion_ruta_y_ancla() {
        // US1-AC6: `mi%20informe.md#secci%C3%B3n` → `mi informe.md` + `sección`.
        let base = temp_base("decode");
        let md = base.join("mi informe.md");
        fs::write(&md, "# sección").unwrap();
        assert_eq!(
            classify_link("mi%20informe.md#secci%C3%B3n", &base),
            LinkAction::OpenInViewer(md, Some("sección".to_string()))
        );
    }

    #[test]
    fn test_classify_md_con_ejecucion_prevalece_markdown() {
        // Edge case spec: un `.md` con permiso `+x` se abre en el visor.
        let base = temp_base("md_exec");
        let md = base.join("notas.md");
        fs::write(&md, b"# notas").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&md, fs::Permissions::from_mode(0o755)).unwrap();
        }
        assert_eq!(
            classify_link("notas.md", &base),
            LinkAction::OpenInViewer(md, None)
        );
    }

    #[test]
    fn test_classify_percent_mal_formado_no_paniquea() {
        let base = temp_base("bad_pct");
        // `%G1` y `%` final se conservan literales: el destino no existe.
        assert!(matches!(
            classify_link("mi%G1doc.md", &base),
            LinkAction::NotFound(_)
        ));
        assert!(matches!(
            classify_link("abc%.md", &base),
            LinkAction::NotFound(_)
        ));
    }

    #[test]
    fn test_classify_secuencia_no_utf8_usa_ruta_original() {
        let base = temp_base("bad_utf8");
        // `%FF` no es UTF-8 válido: se usa la ruta original sin decodificar.
        assert!(matches!(
            classify_link("doc%FF.md", &base),
            LinkAction::NotFound(_)
        ));
    }

    #[test]
    fn test_classify_ruta_absoluta_y_parentesis() {
        let base = temp_base("abs");
        let md = base.join("doc.md");
        fs::write(&md, b"# doc").unwrap();
        let abs = md.to_string_lossy().to_string();
        assert_eq!(
            classify_link(&abs, &base),
            LinkAction::OpenInViewer(md.clone(), None)
        );
        // Ruta con `..` y `.`: se resuelve contra `base_dir` sin normalizar
        // (la canonicalización es asunto del modal, US1-AC7) y clasifica bien.
        fs::create_dir_all(base.join("sub")).unwrap();
        assert_eq!(
            classify_link("./doc.md", &base),
            LinkAction::OpenInViewer(base.join("./doc.md"), None)
        );
        assert!(matches!(
            classify_link("sub/../doc.md", &base),
            LinkAction::OpenInViewer(_, None)
        ));
    }

    #[test]
    fn test_classify_unidad_de_disco_no_es_esquema() {
        let base = temp_base("drive");
        // `C:/x` no debe clasificarse como esquema `c` bloqueado (fila 4).
        let action = classify_link("C:/ruta/fichero.txt", &base);
        assert!(
            !matches!(action, LinkAction::Blocked(_)),
            "obtuvo {action:?}"
        );
    }

    #[test]
    fn test_classify_file_scheme_fragmento() {
        // Regla 3 + ancla: `file:` con `#` conserva el ancla opcional.
        let base = temp_base("file_frag");
        let md = base.join("doc.md");
        fs::write(&md, b"# intro").unwrap();
        let target = format!("file://{}#intro", md.display());
        assert_eq!(
            classify_link(&target, &base),
            LinkAction::OpenInViewer(md, Some("intro".to_string()))
        );
    }

    #[test]
    fn test_wikilink_target_construction() {
        // FR-003 / A-75 (contracts/parser-and-blocks.md §3.2): destino navegable.
        assert_eq!(wikilink_link_target("Otra Nota"), "Otra Nota.md");
        assert_eq!(wikilink_link_target("Carpeta/Nota"), "Carpeta/Nota.md");
        assert_eq!(wikilink_link_target("Nota#Sección"), "Nota.md#Sección");
        assert_eq!(wikilink_link_target("enlace.md"), "enlace.md");
        assert_eq!(wikilink_link_target("enlace.markdown"), "enlace.markdown");
        assert_eq!(wikilink_link_target("enlace.MDOWN"), "enlace.MDOWN");
        assert_eq!(wikilink_link_target("#Ancla"), "#Ancla");
        assert_eq!(wikilink_link_target("mi%20nota"), "mi%20nota.md");
        assert_eq!(wikilink_link_target(""), "");
        assert!(has_markdown_extension("NOTA.MD"));
        assert!(!has_markdown_extension("nota"));
        assert!(!has_markdown_extension("nota.txt"));
    }

    #[test]
    fn test_wikilink_classify_flow() {
        // FR-003: destino existente .md → visor; inexistente → NotFound (el
        // visor lo traduce en aviso de barra de estado sin modal).
        let base = temp_base("wikilink_classify");
        std::fs::create_dir_all(&base).unwrap();
        std::fs::write(base.join("destino.md"), "# Destino\n").unwrap();

        let target = wikilink_link_target("destino");
        assert_eq!(
            classify_link(&target, &base),
            LinkAction::OpenInViewer(base.join("destino.md"), None)
        );
        let with_anchor = wikilink_link_target("destino#Sección");
        assert_eq!(
            classify_link(&with_anchor, &base),
            LinkAction::OpenInViewer(base.join("destino.md"), Some("Sección".to_string()))
        );
        let missing = wikilink_link_target("no_existe");
        assert!(matches!(
            classify_link(&missing, &base),
            LinkAction::NotFound(_)
        ));
        // Un destino con esquema sigue las reglas vigentes (FR-003): `https://x`
        // abre el navegador como cualquier enlace http, sin añadir `.md`.
        assert_eq!(wikilink_link_target("https://x"), "https://x");
        assert!(matches!(
            classify_link("https://x", &base),
            LinkAction::OpenExternal(_)
        ));
        // Percent-decoding vigente sobre el destino construido (A-58).
        std::fs::write(base.join("mi nota.md"), "# ok\n").unwrap();
        assert_eq!(
            classify_link(&wikilink_link_target("mi%20nota"), &base),
            LinkAction::OpenInViewer(base.join("mi nota.md"), None)
        );
    }
}
