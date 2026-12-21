//! Ventanas modales (error, tamaño, confirmación de enlaces, Acerca de/Diagnóstico) — feature `011` / US5.

use super::*;

impl MarkdownViewerApp {
    /// FR-014: cualquier modal abierto tiene prioridad sobre otras acciones.
    pub fn has_open_modal(&self) -> bool {
        self.show_about_modal
            || self.show_diagnostics_modal
            || self.error_modal.is_some()
            || self.confirm_link_modal.is_some()
            || self.pending_large_file.is_some()
            || self.pending_register_confirm.is_some()
            || self.registration_info_modal.is_some()
    }

    /// Feature `010`: ¿hay alguna ventana modal abierta? Desactiva la
    /// navegación por teclado del documento (V9).
    pub(super) fn any_modal_open(&self) -> bool {
        self.show_about_modal
            || self.show_diagnostics_modal
            || self.error_modal.is_some()
            || self.confirm_link_modal.is_some()
            || self.pending_large_file.is_some()
            || self.registration_info_modal.is_some()
            || self.pending_register_confirm.is_some()
    }

    /// Feature `010` / FR-010: cierra la ventana modal superior («Acerca de» o
    /// «Diagnóstico»). Devuelve `true` si había alguna abierta (V14). Las
    /// demás modales conservan su cierre por botón (V13).
    pub(super) fn close_topmost_modal(&mut self) -> bool {
        match topmost_info_modal(self.show_about_modal, self.show_diagnostics_modal) {
            Some(ModalKind::About) => {
                self.show_about_modal = false;
                true
            }
            Some(ModalKind::Diagnostics) => {
                self.show_diagnostics_modal = false;
                true
            }
            None => false,
        }
    }

    pub(super) fn render_modals(&mut self, ctx: &egui::Context) {
        // Feature `010` / FR-009 (Opción A, negocio 2026-12-15): aspa estándar
        // de la barra de título en lugar del botón «Cerrar» (V12). El motor
        // dibuja el aspa cuando la ventana se abre con `open`
        // (egui-0.31.1/src/containers/window.rs::L550).
        if self.show_about_modal {
            let mut open = true;
            egui::Window::new("Acerca de LightMD Viewer")
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!("{APP_NAME} v{}", env!("CARGO_PKG_VERSION")))
                            .size(16.0)
                            .strong(),
                    );
                    ui.add_space(6.0);
                    ui.label("Visor Markdown ultraligero y nativo para Linux y Windows.");
                    ui.label("Construido en Rust con egui / eframe (0 sub-ventanas X11).");
                    ui.add_space(6.0);
                    ui.label("Licencia: MIT");
                    ui.add_space(4.0);
                });
            self.show_about_modal = open;
        }

        if self.show_diagnostics_modal {
            let mut open = true;
            egui::Window::new(format!("Diagnóstico de {APP_NAME}"))
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.monospace(&self.diagnostics_text);
                    ui.add_space(4.0);
                });
            self.show_diagnostics_modal = open;
        }

        if let Some(err_msg) = self.error_modal.clone() {
            egui::Window::new(APP_NAME)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(&err_msg);
                    ui.add_space(10.0);
                    if ui.button("Aceptar").clicked() {
                        self.error_modal = None;
                    }
                });
        }

        // US1-AC1 / FR-003 (A-56): confirmación antes de abrir ejecutables.
        // «Cancelar» es la opción por defecto: Enter y Esc cancelan.
        if let Some(exec_path) = self.confirm_link_modal.clone() {
            let mut decision: Option<bool> = None;
            // US1-AC7: se muestra la ruta canónica, nunca la literal.
            let canonical = exec_path
                .canonicalize()
                .unwrap_or_else(|_| exec_path.clone());
            egui::Window::new("Abrir archivo ejecutable")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label("El enlace apunta a un archivo ejecutable o de script:");
                    ui.monospace(canonical.display().to_string());
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ui.button("Cancelar").clicked() {
                            decision = Some(false);
                        }
                        if ui.button("Abrir").clicked() {
                            decision = Some(true);
                        }
                    });
                });
            if decision.is_none() {
                let cancel = ctx.input(|i| i.key_pressed(Key::Escape) || i.key_pressed(Key::Enter));
                if cancel {
                    decision = Some(false);
                }
            }
            match decision {
                Some(true) => {
                    self.confirm_link_modal = None;
                    if let Err(err) = open::that(&exec_path) {
                        self.status_text = format!("No se pudo abrir el archivo: {err}");
                    }
                }
                Some(false) => {
                    self.confirm_link_modal = None;
                    self.status_text = "Apertura cancelada".to_string();
                }
                None => {}
            }
        }

        if let Some((path, size_bytes)) = self.pending_large_file.clone() {
            egui::Window::new(APP_NAME)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(format!(
                        "El archivo ocupa {:.1} MB.\n\nLos documentos muy grandes pueden tardar en mostrarse.\n¿Abrirlo igualmente?",
                        size_bytes as f64 / 1_000_000.0
                    ));
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ui.button("Abrir igualmente").clicked() {
                            self.pending_large_file = None;
                            // US3: la pausa de la recarga automática termina
                            // cuando el usuario decide (edge case de la spec).
                            self.watch_paused = false;
                            self.open_path(ctx, path.clone(), true);
                        }
                        if ui.button("Cancelar").clicked() {
                            self.pending_large_file = None;
                            self.watch_paused = false;
                            self.status_text = "Apertura cancelada".to_string();
                        }
                    });
                });
        }

        if let Some(pending) = self.pending_register_confirm.clone() {
            egui::Window::new("Confirmar asociación")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(format!(
                        "text/markdown ya está asociado actualmente a «{}».\n\n\
                         ¿Quieres reemplazar esa asociación por LightMD Viewer?",
                        pending.current_default
                    ));
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ui.button("Reemplazar").clicked() {
                            self.confirm_pending_registration(true);
                        }
                        if ui.button("Cancelar").clicked() {
                            self.confirm_pending_registration(false);
                        }
                    });
                });
        }

        if let Some((title, message)) = self.registration_info_modal.clone() {
            egui::Window::new(title)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(message);
                    ui.add_space(10.0);
                    if ui.button("Aceptar").clicked() {
                        self.registration_info_modal = None;
                    }
                });
        }
    }
}

/// Ventana de información que Escape debe cerrar, por precedencia (V14).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModalKind {
    About,
    Diagnostics,
}

/// Feature `010` / FR-010: prioridad de cierre con Escape — «Acerca de» antes
/// que «Diagnóstico»; el resto de modales no se cierran con Escape (V13).
pub fn topmost_info_modal(about: bool, diagnostics: bool) -> Option<ModalKind> {
    if about {
        Some(ModalKind::About)
    } else if diagnostics {
        Some(ModalKind::Diagnostics)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_topmost_info_modal_precedence() {
        // US4 / FR-010 (V14): Escape cierra «Acerca de» antes que «Diagnóstico».
        assert_eq!(
            topmost_info_modal(true, true),
            Some(ModalKind::About),
            "con ambas, primero «Acerca de»"
        );
        assert_eq!(
            topmost_info_modal(false, true),
            Some(ModalKind::Diagnostics)
        );
        assert_eq!(topmost_info_modal(true, false), Some(ModalKind::About));
        assert_eq!(topmost_info_modal(false, false), None);
    }

    #[test]
    fn test_modal_state_gates_navigation_and_escape() {
        // US3/US4 (V9, V13, V14): los estados de modal desactivan la navegación
        // y Escape sólo cierra las ventanas de información.
        let mut app = test_app();
        assert!(!app.any_modal_open());
        assert!(nav_allowed_for(false, app.any_modal_open()));

        app.show_about_modal = true;
        app.search_visible = true;
        assert!(app.any_modal_open());
        assert!(!nav_allowed_for(false, app.any_modal_open()), "V9");
        // Escape cierra la modal, no la búsqueda (FR-010).
        assert!(app.close_topmost_modal());
        assert!(!app.show_about_modal);
        assert!(app.search_visible, "la búsqueda sigue abierta");

        // V13: la modal de error NO se cierra con Escape.
        app.error_modal = Some("x".into());
        assert!(app.any_modal_open());
        assert!(!app.close_topmost_modal());
        assert!(app.error_modal.is_some());

        // US1: la modal de confirmación de ejecutables también desactiva la
        // navegación (V9) y no la cierra Escape global (se cierra en su propio
        // handler con Enter/Esc cancelando, US1-AC1).
        app.error_modal = None;
        app.confirm_link_modal = Some(std::path::PathBuf::from("x.sh"));
        assert!(app.any_modal_open());
        assert!(app.has_open_modal());
        assert!(!nav_allowed_for(false, app.any_modal_open()));
        assert!(!app.close_topmost_modal());
        assert!(app.confirm_link_modal.is_some());

        // Foco de texto: navegación desactivada (V9).
        assert!(!nav_allowed_for(true, false));
    }
}
