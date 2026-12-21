//! Estado del visor, bucle de fotograma y chrome (menú, toolbar, registro) — feature `011` / US5.

use super::document::{LoadError, LoadedDoc};
use super::*;
use std::sync::mpsc::TryRecvError;

impl MarkdownViewerApp {
    // US2 / US3: sondeo de cargas y vigilia del fichero (integración del
    // bucle de fotograma; ver `document.rs` para la lógica de carga).

    /// Sondea la carga en segundo plano (FR-007). Llamado cada fotograma.
    pub(super) fn poll_load_job(&mut self, ctx: &egui::Context) {
        // Se extrae el resultado del canal en un ámbito propio para no
        // mantener prestado `self` al mutar el estado después.
        enum Poll {
            Done(PathBuf, Result<LoadedDoc, LoadError>),
            Pending((PathBuf, Instant)),
            Dead(PathBuf),
        }
        let poll = {
            let Some(job) = &self.load_job else {
                return;
            };
            // La interfaz sigue viva mientras el hilo trabaja (SC-004).
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
            match job.receiver.try_recv() {
                Ok(res) => Poll::Done(job.path.clone(), res),
                Err(TryRecvError::Empty) => Poll::Pending((job.path.clone(), job.started_at)),
                Err(TryRecvError::Disconnected) => Poll::Dead(job.path.clone()),
            }
        };
        match poll {
            Poll::Done(path, Ok(doc)) => {
                self.load_job = None;
                self.apply_loaded_doc(ctx, path, doc);
            }
            Poll::Done(_, Err(LoadError::Io(err))) => {
                self.load_job = None;
                self.error_modal = Some(format!("No se pudo leer el archivo:\n{err}"));
            }
            Poll::Done(path, Err(LoadError::TooLarge(len))) => {
                self.load_job = None;
                self.pending_large_file = Some((path, len));
            }
            Poll::Pending((path, started_at)) => {
                self.status_text = format!(
                    "Cargando… {} ({:.1} s)",
                    path.display(),
                    started_at.elapsed().as_secs_f64()
                );
            }
            Poll::Dead(path) => {
                self.load_job = None;
                self.error_modal = Some(format!("No se pudo leer el archivo:\n{}", path.display()));
            }
        }
    }

    /// Cancela la carga en segundo plano conservando el documento anterior
    /// (US2-AC5).
    pub(super) fn cancel_load_job(&mut self) -> bool {
        if self.load_job.take().is_some() {
            self.status_text = "Carga cancelada".to_string();
            true
        } else {
            false
        }
    }

    /// Activa/desactiva la recarga automática (US3, FR-008). Sin persistencia
    /// (NFR-003): el estado vive solo en la sesión.
    pub fn set_watch(&mut self, enabled: bool) {
        self.watch_enabled = enabled;
        self.watch_stamp = None;
        self.watch_last_poll = None;
        self.watch_paused = false;
    }

    /// US3 / FR-008: sondeo del fichero vigilado cada ~500 ms (≤ 1,5 s de
    /// latencia de detección, US3-AC1).
    pub(super) fn poll_watch(&mut self, ctx: &egui::Context) {
        if !self.watch_enabled || self.watch_paused || self.load_job.is_some() {
            return;
        }
        let Some(path) = self.current_file.clone() else {
            return;
        };
        if let Some(last) = self.watch_last_poll {
            if last.elapsed() < std::time::Duration::from_millis(500) {
                return;
            }
        }
        self.watch_last_poll = Some(Instant::now());
        // Seguir sondeando mientras el modo esté activo.
        ctx.request_repaint_after(std::time::Duration::from_millis(500));

        match crate::watch::FileStamp::from_path(&path) {
            None => {
                // US3-AC3: fichero desaparecido/inaccesible → aviso, el
                // documento se mantiene y se sigue sondeando.
                self.status_text = format!(
                    "Fichero no accesible (se sigue vigilando): {}",
                    path.display()
                );
            }
            Some(now) => {
                let prev = self.watch_stamp.get_or_insert(now);
                if crate::watch::file_changed(*prev, now) {
                    *prev = now;
                    self.auto_reload(ctx);
                } else {
                    *prev = now;
                }
            }
        }
    }

    /// Recarga automática del documento vigente (US3-AC2), conservando la
    /// posición de scroll proporcional y, si el scroll estaba al final,
    /// permaneciendo al final (estilo `tail -f`, US3-AC4).
    fn auto_reload(&mut self, ctx: &egui::Context) {
        let (offset, content_h, view_h) = self.scroll_metrics;
        let keep_end = crate::watch::at_document_end(offset, content_h, view_h);
        let Some(path) = self.current_file.clone() else {
            return;
        };
        let target_generation = self.doc_generation.wrapping_add(1);
        self.pending_scroll_restore = Some((offset, content_h, keep_end, target_generation));
        // `force_large = false`: si el fichero crece por encima de 8 MB aparece
        // el modal de tamaño y la recarga automática se pausa (edge cases).
        self.open_path(ctx, path, false);
        if self.pending_large_file.is_some() {
            self.watch_paused = true;
        }
    }

    pub fn new(
        cc: &eframe::CreationContext<'_>,
        initial_file: Option<PathBuf>,
        dark_mode: Option<bool>,
        debug: bool,
        watch: bool,
    ) -> Self {
        let is_dark = dark_mode.unwrap_or_else(detect_system_dark_mode);
        apply_egui_theme(&cc.egui_ctx, is_dark);
        // A-14 / FR-014: la fuente bold embebida se registra una sola vez.
        register_bold_font(&cc.egui_ctx);

        // A-15 / FR-015: se reutiliza el PNG ya decodificado por `app_icon_data`
        // en lugar de decodificarlo una segunda vez.
        let toolbar_icon = app_icon_data().map(|data| {
            let color_image = egui::ColorImage::from_rgba_unmultiplied(
                [data.width as usize, data.height as usize],
                &data.rgba,
            );
            cc.egui_ctx
                .load_texture("lightmd_toolbar_icon", color_image, TextureOptions::LINEAR)
        });

        let mut app = Self {
            current_file: None,
            blocks: Vec::new(),
            dark_mode: is_dark,
            debug,
            zoom: 1.0,
            status_text: "Listo".to_string(),
            search_visible: false,
            search_focus_requested: false,
            search_query: String::new(),
            last_search_query: String::new(),
            search_matches: Vec::new(),
            search_index: None,
            search_truncated: false,
            scroll_to_match: false,
            show_about_modal: false,
            show_diagnostics_modal: false,
            diagnostics_text: String::new(),
            error_modal: None,
            confirm_link_modal: None,
            pending_large_file: None,
            heading_anchors: Vec::new(),
            pending_scroll_to_block: None,
            footnote_ref_blocks: HashMap::new(),
            footnote_numbers: HashMap::new(),
            footnote_section_block: None,
            registration_state: None,
            pending_register_confirm: None,
            registration_info_modal: None,
            highlight_cache: RefCell::new(HashMap::new()),
            pending_chars: None,
            pending_scroll_offset: None,
            scroll_metrics: (0.0, 0.0, 0.0),
            frame_stats: (0, 0.0, 0.0),
            load_job: None,
            layout_cache: document::BlockLayoutCache::default(),
            doc_generation: 0,
            watch_enabled: watch,
            watch_stamp: None,
            watch_paused: false,
            watch_last_poll: None,
            pending_scroll_restore: None,
            toolbar_icon,
        };

        if let Some(path) = initial_file {
            app.open_path(&cc.egui_ctx, path, false);
        }

        app
    }

    pub fn toggle_theme(&mut self, ctx: &egui::Context) {
        self.dark_mode = !self.dark_mode;
        apply_egui_theme(ctx, self.dark_mode);
    }

    /// A-15: método único de cambio de zoom (antes la fórmula y el rango
    /// `[0.7, 2.0]` estaban duplicados en los atajos y en el menú «Ver»).
    pub(super) fn apply_zoom(&mut self, delta: f32) {
        self.zoom = (self.zoom + delta).clamp(ZOOM_MIN, ZOOM_MAX);
    }

    /// A-15: restablecimiento de zoom centralizado.
    pub(super) fn reset_zoom(&mut self) {
        self.zoom = ZOOM_DEFAULT;
    }

    /// SC-003: acumula el coste de cada fotograma y registra un resumen
    /// (media y máximo cada 120 fotogramas) en `lightmd.log` con `--debug`.
    pub(super) fn record_frame_metric(&mut self, elapsed: std::time::Duration) {
        let ms = elapsed.as_secs_f64() * 1000.0;
        self.frame_stats.0 += 1;
        self.frame_stats.1 += ms;
        self.frame_stats.2 = self.frame_stats.2.max(ms);
        if self.frame_stats.0 >= 120 {
            let (count, sum, max) = self.frame_stats;
            diagnostics::append_entry(&format!(
                "frame: media {:.2} ms, máx {:.2} ms sobre {} fotogramas",
                sum / f64::from(count),
                max,
                count
            ));
            self.frame_stats = (0, 0.0, 0.0);
        }
    }

    /// Feature `010` / FR-003 (cierra A-51): la selección de texto copia el
    /// texto de dibujo; aquí se sustituye por la ventana equivalente del texto
    /// fuente (`data-model.md`: `EventoCopia.texto_copiado`, V7–V8).
    pub(super) fn remap_copy_commands(ctx: &egui::Context) {
        use egui::OutputCommand;
        ctx.output_mut(|output| {
            for cmd in output.commands.iter_mut() {
                if let OutputCommand::CopyText(text) = cmd {
                    if let Some(source) = fonts::map_copied_text(text) {
                        *text = source;
                    }
                }
            }
        });
    }

    pub(super) fn render_menubar(&mut self, ctx: &egui::Context, ui: &mut Ui) {
        egui::menu::bar(ui, |ui| {
            ui.menu_button("Archivo", |ui| {
                if ui.button("Abrir…  (Ctrl+O)").clicked() {
                    ui.close_menu();
                    self.open_file_dialog(ctx);
                }
                if ui.button("Recargar  (F5)").clicked() {
                    ui.close_menu();
                    self.reload_file(ctx);
                }
                ui.separator();
                if ui.button("Salir  (Ctrl+Q)").clicked() {
                    ui.close_menu();
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });

            ui.menu_button("Ver", |ui| {
                if ui.button("Buscar  (Ctrl+F)").clicked() {
                    ui.close_menu();
                    self.show_search();
                }
                if ui.button("Cambiar tema  (Ctrl+D)").clicked() {
                    ui.close_menu();
                    self.toggle_theme(ctx);
                }
                ui.separator();
                if ui.button("Aumentar zoom  (Ctrl++)").clicked() {
                    self.apply_zoom(0.1);
                    ui.close_menu();
                }
                if ui.button("Reducir zoom  (Ctrl+-)").clicked() {
                    self.apply_zoom(-0.1);
                    ui.close_menu();
                }
                if ui.button("Restablecer zoom  (Ctrl+0)").clicked() {
                    self.reset_zoom();
                    ui.close_menu();
                }
            });

            ui.menu_button("Opciones", |ui| {
                if self.registration_state.is_none() {
                    self.registration_state = Some(registration::query_registration_state());
                }
                let state_label = match self.registration_state {
                    Some(RegistrationState::Registered) => "Estado: Registrado",
                    Some(RegistrationState::NotRegistered) => "Estado: No registrado",
                    _ => "Estado: Desconocido",
                };
                ui.label(state_label);
                ui.separator();
                // US3 / FR-008: recarga automática (sin persistencia, NFR-003).
                let mut watch = self.watch_enabled;
                if ui
                    .checkbox(&mut watch, "Recargar automáticamente")
                    .changed()
                {
                    self.set_watch(watch);
                }
                ui.separator();
                if ui.button("Registrar").clicked() {
                    ui.close_menu();
                    self.handle_register();
                }
                if ui.button("Anular Registro").clicked() {
                    ui.close_menu();
                    self.handle_unregister();
                }
            });

            ui.menu_button("Ayuda", |ui| {
                if ui.button("Acerca de").clicked() {
                    ui.close_menu();
                    self.show_about_modal = true;
                }
                if ui.button("Diagnóstico").clicked() {
                    ui.close_menu();
                    self.diagnostics_text = diagnostics::system_report(env!("CARGO_PKG_VERSION"));
                    let _ = diagnostics::append_entry("diagnóstico solicitado por el usuario");
                    self.show_diagnostics_modal = true;
                }
            });
        });
    }

    pub(super) fn handle_register(&mut self) {
        match registration::prepare_register() {
            Ok(RegisterPlanOutcome::Ready { actions, feedback }) => {
                match registration::execute_register(&actions) {
                    Ok(()) => self.apply_registration_feedback(feedback),
                    Err(err) => self.report_registration_error(err),
                }
            }
            Ok(RegisterPlanOutcome::NeedsConfirmation {
                current_default,
                actions_on_confirm,
            }) => {
                self.pending_register_confirm = Some(PendingLinuxConfirm {
                    current_default,
                    actions: actions_on_confirm,
                });
            }
            Ok(RegisterPlanOutcome::RefusedForeignDesktop { path }) => {
                let message = format!(
                    "Ya existe una entrada de escritorio ajena en {}.\n\
                     No se ha modificado para respetar la configuración del sistema.\n\
                     Renómbrala o elimínala manualmente si deseas que LightMD la sustituya.",
                    path.display()
                );
                self.report_registration_error(message);
            }
            Err(err) => self.report_registration_error(err),
        }
    }

    pub(super) fn handle_unregister(&mut self) {
        match registration::prepare_unregister() {
            Ok(UnregisterPlanOutcome::NothingToDo) => {
                diagnostics::append_entry("registro: no hay nada que anular");
                self.status_text = "No hay registro de LightMD que anular".to_string();
                self.registration_state = Some(RegistrationState::NotRegistered);
            }
            Ok(UnregisterPlanOutcome::Ready { actions, summary }) => {
                match registration::execute_unregister(&actions) {
                    Ok(()) => {
                        diagnostics::append_entry("registro: anulación completada");
                        self.status_text = summary;
                        self.registration_state = Some(registration::query_registration_state());
                    }
                    Err(err) => self.report_registration_error(err),
                }
            }
            Err(err) => self.report_registration_error(err),
        }
    }

    pub(super) fn apply_registration_feedback(&mut self, feedback: RegistrationFeedback) {
        match feedback {
            RegistrationFeedback::StatusMessage(message) => {
                diagnostics::append_entry(&format!("registro: {message}"));
                self.status_text = message;
            }
            RegistrationFeedback::InfoModal { title, message } => {
                diagnostics::append_entry(&format!("registro: {title}"));
                self.registration_info_modal = Some((title, message));
            }
        }
        self.registration_state = Some(registration::query_registration_state());
    }

    pub(super) fn report_registration_error(&mut self, err: String) {
        diagnostics::append_entry(&format!("registro: ERROR {err}"));
        self.status_text = "No se pudo completar la operación de registro".to_string();
        self.registration_info_modal = Some(("Registro de LightMD".to_string(), err));
        self.registration_state = Some(RegistrationState::Unknown);
    }

    pub(super) fn confirm_pending_registration(&mut self, confirm: bool) {
        let Some(pending) = self.pending_register_confirm.take() else {
            return;
        };
        if !confirm {
            self.status_text = "Registro cancelado; se conserva la asociación actual".to_string();
            return;
        }
        match registration::execute_register(&pending.actions) {
            Ok(()) => {
                diagnostics::append_entry("registro: confirmado reemplazo de asociación previa");
                self.status_text = "LightMD registrado para abrir archivos .md".to_string();
                self.registration_state = Some(registration::query_registration_state());
            }
            Err(err) => self.report_registration_error(err),
        }
    }

    pub(super) fn render_toolbar(
        &mut self,
        ctx: &egui::Context,
        ui: &mut Ui,
        palette: &ThemePalette,
    ) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if let Some(tex) = &self.toolbar_icon {
                ui.add(egui::Image::new((tex.id(), Vec2::splat(22.0))));
            }
            if ui.button("📂 Abrir").clicked() {
                self.open_file_dialog(ctx);
            }
            if ui
                .add_enabled(
                    self.current_file.is_some(),
                    egui::Button::new("🔄 Recargar"),
                )
                .clicked()
            {
                self.reload_file(ctx);
            }
            let theme_label = if self.dark_mode {
                "☀ Claro"
            } else {
                "🌙 Oscuro"
            };
            if ui.button(theme_label).clicked() {
                self.toggle_theme(ctx);
            }
            if ui.button("🔍 Buscar").clicked() {
                if self.search_visible {
                    self.hide_search();
                } else {
                    self.show_search();
                }
            }

            ui.add_space(8.0);
            let file_label = self
                .current_file
                .as_ref()
                .map(|p| display_file_name(p))
                .unwrap_or_else(|| "Ningún archivo abierto".to_string());
            ui.label(RichText::new(file_label).color(palette.muted_fg).strong());
        });
    }
}

impl eframe::App for MarkdownViewerApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // SC-003 / US2: inicio de la medición de fotograma (solo con `--debug`).
        let frame_started = Instant::now();
        // US2 / FR-007: sondeo de la carga en segundo plano, si la hay.
        self.poll_load_job(ctx);
        // US3 / FR-008: sondeo del fichero vigilado (recarga automática).
        self.poll_watch(ctx);
        // FR-007: cobertura de glifos del documento recién abierto. Se hace aquí
        // porque egui no expone fuentes antes del primer `run`.
        if let Some((chars, normalize)) = self.pending_chars.take() {
            fonts::set_display_state(collect_missing_chars(ctx, chars), normalize);
        }

        // Feature `010` / FR-003: registro de copia nuevo por fotograma.
        fonts::clear_copy_registry();

        self.handle_shortcuts(ctx);

        // FR-013–FR-015: arrastre de ficheros sobre la ventana.
        let (is_hovering, dropped_paths) = ctx.input(|input| {
            let hovering = !input.raw.hovered_files.is_empty();
            let dropped = input
                .raw
                .dropped_files
                .iter()
                .map(|file| file.path.clone())
                .collect::<Vec<_>>();
            (hovering, dropped)
        });
        if !dropped_paths.is_empty() {
            match classify_dropped_files(&dropped_paths, self.has_open_modal()) {
                DropDecision::IgnoredModalOpen => {
                    self.status_text =
                        "Cierra el diálogo actual para abrir el archivo arrastrado".to_string();
                }
                DropDecision::NoLocalPaths => {
                    self.status_text = "Solo se pueden abrir archivos locales".to_string();
                }
                DropDecision::OpenFile {
                    primary,
                    ignored_extras,
                } => {
                    self.open_path(ctx, primary, false);
                    if !ignored_extras.is_empty() && !self.has_open_modal() {
                        let names: Vec<String> = ignored_extras
                            .iter()
                            .map(|path| display_file_name(path))
                            .collect();
                        diagnostics::append_entry(&format!(
                            "arrastre: abierto 1 archivo; ignorados {}: {}",
                            ignored_extras.len(),
                            names.join(", ")
                        ));
                        self.status_text = format!(
                            "{} | {} archivo(s) ignorado(s): {}",
                            self.status_text,
                            ignored_extras.len(),
                            names.join(", ")
                        );
                    }
                }
            }
        }

        let palette = if self.dark_mode {
            ThemePalette::dark()
        } else {
            ThemePalette::light()
        };

        egui::TopBottomPanel::top("menubar_panel").show(ctx, |ui| {
            self.render_menubar(ctx, ui);
        });

        egui::TopBottomPanel::top("toolbar_panel")
            .frame(
                egui::Frame::NONE
                    .fill(palette.surface_bg)
                    .inner_margin(Margin::symmetric(10, 6))
                    .stroke(Stroke::new(1.0f32, palette.table_border)),
            )
            .show(ctx, |ui| {
                self.render_toolbar(ctx, ui, &palette);
                if self.search_visible {
                    ui.add_space(4.0);
                    self.render_search_bar(ui);
                }
            });

        egui::TopBottomPanel::bottom("statusbar_panel")
            .frame(
                egui::Frame::NONE
                    .fill(palette.surface_bg)
                    .inner_margin(Margin::symmetric(10, 4))
                    .stroke(Stroke::new(1.0f32, palette.table_border)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(&self.status_text)
                            .size(12.0)
                            .color(palette.muted_fg),
                    );
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("Zoom: {:.0}%", self.zoom * 100.0))
                                .size(12.0)
                                .color(palette.muted_fg),
                        );
                    });
                });
            });

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(palette.bg))
            .show(ctx, |ui| {
                self.render_document(ctx, ui, &palette);
            });

        // FR-015: aviso visible mientras se arrastra un elemento sobre la ventana.
        if is_hovering && !self.has_open_modal() {
            egui::Area::new(egui::Id::new("drop_hint_overlay"))
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    egui::Frame::NONE
                        .fill(palette.surface_bg)
                        .stroke(Stroke::new(2.0f32, palette.link_fg))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::same(18))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new("Suelta para abrir")
                                    .size(20.0)
                                    .strong()
                                    .color(palette.fg),
                            );
                        });
                });
        }

        self.render_modals(ctx);

        // Feature `010` / FR-003 (A-51): la copia debe devolver el texto
        // fuente del documento, no el texto de dibujo (V7–V8).
        Self::remap_copy_commands(ctx);

        // SC-003 / US2: métrica de tiempo de fotograma bajo `--debug`. El
        // repintado forzado permite medir también con la ventana inactiva.
        if self.debug {
            self.record_frame_metric(frame_started.elapsed());
            ctx.request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::search::append_text_with_search;
    use super::*;

    #[test]
    fn test_composite_copy_returns_source_text() {
        // US1 / FR-003 (V7, cierra A-51): copiar la representación devuelve el
        // texto original de la secuencia.
        fonts::clear_copy_registry();
        let palette = ThemePalette::light();
        let fmt = TextFormat::default();
        let mut job = LayoutJob::default();
        let mut counter = 0usize;
        append_text_with_search(
            &mut job,
            "a\u{1F1EA}\u{1F1F8}b",
            &fmt,
            false,
            "",
            None,
            &mut counter,
            &palette,
        );
        assert_eq!(job_text(&job), "a\u{1F3F4}\u{200B}b");
        assert_eq!(
            fonts::map_copied_text("a\u{1F3F4}\u{200B}b").as_deref(),
            Some("a\u{1F1EA}\u{1F1F8}b"),
            "el texto copiado vuelve al original byte a byte"
        );
        fonts::clear_copy_registry();
    }
}
