//! Atajos de teclado y navegación del documento — feature `011` / US5.

use super::*;

impl MarkdownViewerApp {
    pub(super) fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        let mut do_open = false;
        let mut do_quit = false;
        let mut do_search = false;
        let mut do_theme = false;
        let mut do_reload = false;
        let mut do_escape = false;
        let mut zoom_delta: Option<f32> = None;
        let mut zoom_reset = false;

        // Feature `010` / FR-007 / FR-008: la navegación por teclado se
        // desactiva con el foco en un campo de texto (búsqueda) o con una
        // ventana modal abierta (V9, V11).
        let nav_allowed = nav_allowed_for(ctx.wants_keyboard_input(), self.any_modal_open());

        ctx.input_mut(|input| {
            if input.consume_key(Modifiers::CTRL, Key::O) {
                do_open = true;
            }
            if input.consume_key(Modifiers::CTRL, Key::Q) {
                do_quit = true;
            }
            if input.consume_key(Modifiers::CTRL, Key::F) {
                do_search = true;
            }
            if input.consume_key(Modifiers::CTRL, Key::D) {
                do_theme = true;
            }
            if input.consume_key(Modifiers::NONE, Key::F5) {
                do_reload = true;
            }
            if input.consume_key(Modifiers::NONE, Key::Escape) {
                do_escape = true;
            }
            if input.consume_key(Modifiers::CTRL, Key::Plus)
                || input.consume_key(Modifiers::CTRL, Key::Equals)
            {
                zoom_delta = Some(0.1);
            }
            if input.consume_key(Modifiers::CTRL, Key::Minus) {
                zoom_delta = Some(-0.1);
            }
            if input.consume_key(Modifiers::CTRL, Key::Num0) {
                zoom_reset = true;
            }
            // Feature `010` / FR-007: navegación por teclado del documento
            // (`data-model.md`: `AccionNavegacion`). Desactivada con el foco en
            // la búsqueda o con una ventana modal abierta (V9, V11); `←`/`→`
            // quedan sin asignar.
            if nav_allowed {
                let action = if input.consume_key(Modifiers::NONE, Key::ArrowUp) {
                    Some(NavAction::LineUp)
                } else if input.consume_key(Modifiers::NONE, Key::ArrowDown) {
                    Some(NavAction::LineDown)
                } else if input.consume_key(Modifiers::NONE, Key::PageUp) {
                    Some(NavAction::PageUp)
                } else if input.consume_key(Modifiers::NONE, Key::PageDown) {
                    Some(NavAction::PageDown)
                } else if input.consume_key(Modifiers::NONE, Key::Home) {
                    Some(NavAction::DocStart)
                } else if input.consume_key(Modifiers::NONE, Key::End) {
                    Some(NavAction::DocEnd)
                } else {
                    None
                };
                if let Some(action) = action {
                    let (offset, content_h, view_h) = self.scroll_metrics;
                    // V10: documentos cortos → no-op sin error.
                    self.pending_scroll_offset =
                        Some(nav_target(action, offset, content_h, view_h, self.zoom));
                }
            }
        });

        if do_open {
            self.open_file_dialog(ctx);
        }
        if do_quit {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if do_search {
            self.show_search();
        }
        if do_theme {
            self.toggle_theme(ctx);
        }
        if do_reload {
            self.reload_file(ctx);
        }
        if do_escape {
            // Feature `010` / FR-010: Escape cierra primero la ventana modal
            // (Acerca de/Diagnóstico, V14); después cancela una carga en
            // segundo plano en curso (US2-AC5) y sólo si no hay nada de eso,
            // la barra de búsqueda (comportamiento previo).
            if !self.close_topmost_modal() && !self.cancel_load_job() && self.search_visible {
                self.hide_search();
            }
        }
        if let Some(d) = zoom_delta {
            self.apply_zoom(d);
        }
        if zoom_reset {
            self.reset_zoom();
        }
    }
}

/// Acción de navegación del documento asociada a una tecla (FR-007).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavAction {
    LineUp,
    LineDown,
    PageUp,
    PageDown,
    DocStart,
    DocEnd,
}

/// Offset objetivo de una acción de navegación, acotado al contenido (V10).
/// Una página deja una línea de continuidad (research.md R2).
pub fn nav_target(action: NavAction, offset: f32, content_h: f32, view_h: f32, zoom: f32) -> f32 {
    let line = 24.0 * zoom.max(0.1);
    let page = (view_h - line).max(line);
    let max_off = (content_h - view_h).max(0.0);
    let target = match action {
        NavAction::LineUp => offset - line,
        NavAction::LineDown => offset + line,
        NavAction::PageUp => offset - page,
        NavAction::PageDown => offset + page,
        NavAction::DocStart => 0.0,
        NavAction::DocEnd => max_off,
    };
    target.clamp(0.0, max_off)
}

/// Feature `010` / FR-007 (V9): la navegación por teclado solo está permitida
/// sin foco en campos de texto y sin ventanas modales abiertas.
pub fn nav_allowed_for(wants_keyboard_input: bool, modal_open: bool) -> bool {
    !wants_keyboard_input && !modal_open
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_nav_target_line_page_and_bounds() {
        // US3 / `AccionNavegacion` (V10): una línea, una página con continuidad,
        // inicio/fin de documento y acotado al contenido.
        assert_eq!(
            nav_target(NavAction::LineDown, 0.0, 1000.0, 400.0, 1.0),
            24.0
        );
        assert_eq!(nav_target(NavAction::LineUp, 30.0, 1000.0, 400.0, 1.0), 6.0);
        // Página = vista − 1 línea = 376.
        assert_eq!(
            nav_target(NavAction::PageDown, 0.0, 1000.0, 400.0, 1.0),
            376.0
        );
        assert_eq!(
            nav_target(NavAction::DocStart, 500.0, 1000.0, 400.0, 1.0),
            0.0
        );
        assert_eq!(
            nav_target(NavAction::DocEnd, 0.0, 1000.0, 400.0, 1.0),
            600.0
        );
        // Acotado: ni negativo ni más allá del final (V10).
        assert_eq!(nav_target(NavAction::LineUp, 0.0, 1000.0, 400.0, 1.0), 0.0);
        assert_eq!(nav_target(NavAction::DocEnd, 0.0, 300.0, 400.0, 1.0), 0.0);
        assert_eq!(nav_target(NavAction::PageDown, 0.0, 300.0, 400.0, 1.0), 0.0);
    }
}
