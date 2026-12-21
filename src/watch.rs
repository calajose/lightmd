//! Vigilia de ficheros y recarga automática (feature `011` / US3, FR-008).
//!
//! Lógica pura sin dependencias de GUI: sondeo por `FileStamp` con `std`
//! (sin `notify`, NFR-001). Contrato: `specs/011-hardening-performance/data-model.md`
//! (`FileStamp`) y `contracts/viewer-interactions.md` §3.

use std::fs;
use std::path::Path;
use std::time::SystemTime;

/// US3 / FR-008 (`data-model.md` `FileStamp`): sello de estado de un fichero.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileStamp {
    /// `None` si el sistema de ficheros no expone `mtime`.
    pub mtime: Option<SystemTime>,
    pub len: u64,
}

impl FileStamp {
    /// Sello actual de `path`; `None` si no se puede leer (fichero
    /// desaparecido o inaccesible).
    pub fn from_path(path: &Path) -> Option<FileStamp> {
        let meta = fs::metadata(path).ok()?;
        Some(FileStamp {
            mtime: meta.modified().ok(),
            len: meta.len(),
        })
    }
}

/// ¿Cambió el fichero entre dos sondeos? (`data-model.md` `FileStamp`).
///
/// `true` si difiere `mtime` o `len`. Si `mtime` falta en ambos lados no
/// cuenta como cambio y manda `len` (regla de `data-model.md`).
pub fn file_changed(prev: FileStamp, now: FileStamp) -> bool {
    match (prev.mtime, now.mtime) {
        (Some(a), Some(b)) => a != b || prev.len != now.len,
        _ => prev.len != now.len,
    }
}

/// Posición de scroll proporcional tras una recarga (US3-AC2): conserva la
/// fracción del documento que estaba visible.
///
/// `fracción = prev_offset / prev_content`; el resultado se aplica sobre el
/// nuevo `new_content`. Un contenido previo vacío devuelve `0.0`.
pub fn proportional_offset(prev_offset: f32, prev_content: f32, new_content: f32) -> f32 {
    if prev_content <= 0.0 {
        return 0.0;
    }
    let fraction = (prev_offset / prev_content).clamp(0.0, 1.0);
    fraction * new_content
}

/// ¿El scroll estaba al final del documento? (estilo `tail -f`, US3-AC4).
pub fn at_document_end(offset: f32, content_h: f32, view_h: f32) -> bool {
    content_h > 0.0 && offset + view_h >= content_h - 1.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_file_changed_detecta_mtime_y_len() {
        let t1 = SystemTime::UNIX_EPOCH;
        let t2 = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1);
        let a = FileStamp {
            mtime: Some(t1),
            len: 10,
        };
        // Mismo sello: sin cambio.
        assert!(!file_changed(a, a));
        // Cambia mtime: cambio.
        let b = FileStamp {
            mtime: Some(t2),
            len: 10,
        };
        assert!(file_changed(a, b));
        // Cambia solo len: cambio.
        let c = FileStamp {
            mtime: Some(t1),
            len: 11,
        };
        assert!(file_changed(a, c));
    }

    #[test]
    fn test_file_changed_sin_mtime_manda_len() {
        // `mtime` ausente en ambos lados no cuenta como cambio (data-model.md).
        let a = FileStamp {
            mtime: None,
            len: 3,
        };
        assert!(!file_changed(a, a));
        let b = FileStamp {
            mtime: None,
            len: 4,
        };
        assert!(file_changed(a, b));
        // `mtime` presente solo en un lado: se compara `len`.
        let c = FileStamp {
            mtime: Some(SystemTime::UNIX_EPOCH),
            len: 3,
        };
        assert!(!file_changed(a, c));
    }

    #[test]
    fn test_file_stamp_from_path() {
        let dir = std::env::temp_dir().join("lightmd_watch_test");
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("watched.txt");
        std::fs::write(&f, "abc").unwrap();
        let stamp = FileStamp::from_path(&f).expect("el fichero existe");
        assert_eq!(stamp.len, 3);
        // Un fichero inexistente no tiene sello.
        assert!(FileStamp::from_path(&dir.join("nope.txt")).is_none());
    }

    #[test]
    fn test_proportional_offset_conserva_la_fraccion() {
        // Mitad del documento visible → mitad del nuevo documento.
        assert!((proportional_offset(500.0, 1000.0, 2000.0) - 1000.0).abs() < 0.001);
        // Documento previo vacío → inicio.
        assert_eq!(proportional_offset(100.0, 0.0, 500.0), 0.0);
        // Acotado a [0, 1].
        assert_eq!(proportional_offset(-10.0, 100.0, 500.0), 0.0);
        assert_eq!(proportional_offset(200.0, 100.0, 500.0), 500.0);
    }

    #[test]
    fn test_at_document_end() {
        assert!(at_document_end(900.0, 1000.0, 100.0));
        assert!(!at_document_end(500.0, 1000.0, 100.0));
        assert!(!at_document_end(0.0, 0.0, 100.0), "documento vacío");
    }
}
