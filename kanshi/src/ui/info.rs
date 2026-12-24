use super::*;
use crate::apps::{self, Local, References, Source, Version};
use std::path::PathBuf;

#[derive(Default)]
pub(super) struct Info {
    local: Local,
    current: Option<Id>,
    meta: Option<Version>,
    note: String,
    looking: Option<mpsc::Receiver<References>>,
    result: Option<References>,
    loading: Option<mpsc::Receiver<Option<Version>>>,
    error: Option<String>,
    editing: bool,
    initialized: bool,
}

impl Info {
    fn select(&mut self, ctx: &Context, id: Id, path: PathBuf) {
        if self.current == Some(id) {
            return;
        }
        if !self.initialized {
            self.local = Local::load();
            self.initialized = true;
        }
        self.current = Some(id);
        self.looking = None;
        self.result = None;
        self.meta = None;
        self.error = None;
        self.editing = false;
        self.note = self.local.note(&path).unwrap_or_default().into();
        let ctx = ctx.clone();
        let (send, recv) = mpsc::channel();
        self.loading = Some(recv);
        std::thread::spawn(move || {
            let _ = send.send(apps::metadata(&path));
            ctx.request_repaint();
        });
    }

    fn details(&mut self, ui: &mut Ui, path: PathBuf, id: Id, en: bool) {
        let t = |hu, eng| if en { eng } else { hu };
        self.select(ui.ctx(), id, path.clone());
        if let Some(rx) = &self.loading
            && let Ok(meta) = rx.try_recv()
        {
            self.meta = meta;
            self.loading = None;
        }
        if let Some(rx) = &self.looking
            && let Ok(rows) = rx.try_recv()
        {
            self.result = Some(rows);
            self.looking = None;
        }
        let custom = self.local.note(&path).is_some();
        let own = custom || Local::automatic(&path);
        let allowed = self.local.public_name(&path);
        let label = if own {
            t("SAJÁT FEJLESZTÉS", "LOCAL DEVELOPMENT")
        } else {
            t("HELYI FÁJLADATOK", "LOCAL FILE METADATA")
        };
        ui.label(
            RichText::new(label)
                .color(if own { MINT } else { CYAN })
                .monospace(),
        );
        ui.add(
            Label::new(
                RichText::new(path.display().to_string())
                    .color(GREY)
                    .size(12.),
            )
            .wrap(),
        );
        if let Some(meta) = &self.meta {
            for (title, v) in [
                (t("Leírás", "Description"), &meta.description),
                (t("Termék", "Product"), &meta.product),
                (t("Cég", "Company"), &meta.company),
                (t("Verzió", "Version"), &meta.number),
            ] {
                if !v.is_empty() {
                    ui.add(Label::new(format!("{title}   ·   {v}")).wrap());
                }
            }
        } else if self.loading.is_none() {
            ui.label(t(
                "Nincs olvasható verzióadat.",
                "No readable version resource.",
            ));
        }
        if own {
            ui.label(
                RichText::new(t(
                    "Kizárólag helyi adatok. Online keresés letiltva.",
                    "Local data only. Online lookup disabled.",
                ))
                .color(MINT),
            );
            if !self.note.is_empty() && !self.editing {
                ui.add(Label::new(&self.note).wrap());
            }
            if id.pid == std::process::id() {
                ui.label(t(
                    "Kanshi – natív Windows-folyamatfigyelő és HyMeKo-lekérdező.",
                    "Kanshi – native Windows process monitor with HyMeKo queries.",
                ));
            }
        }
        if self.editing {
            ui.add(
                TextEdit::singleline(&mut self.note)
                    .desired_width(f32::INFINITY)
                    .char_limit(600)
                    .hint_text(t("Saját megjegyzés", "Local description")),
            );
            ui.horizontal_wrapped(|ui| {
                if ui.button(t("Mentés helyben", "Save locally")).clicked() {
                    match self.local.save(&path, Some(&self.note)) {
                        Ok(()) => {
                            self.result = None;
                            self.editing = false;
                            self.error = None;
                        }
                        Err(e) => self.error = Some(e.to_string()),
                    }
                }
                if custom && ui.button(t("Jelölés törlése", "Remove label")).clicked() {
                    match self.local.save(&path, None) {
                        Ok(()) => {
                            self.note.clear();
                            self.editing = false;
                            self.error = None;
                        }
                        Err(e) => self.error = Some(e.to_string()),
                    }
                }
                if ui.button(t("Mégse", "Cancel")).clicked() {
                    self.note = self.local.note(&path).unwrap_or_default().into();
                    self.editing = false;
                }
            });
        } else if self.looking.is_none()
            && ui
                .button(if own {
                    t("Saját leírás", "Edit local note")
                } else {
                    t("Saját fejlesztésként jelölöm", "Mark as my software")
                })
                .clicked()
        {
            self.editing = true;
        }
        if let Some(msg) = &self.error {
            ui.colored_label(RED, msg);
        }
        if own || self.editing {
            return;
        }
        ui.add_space(6.);
        ui.separator();
        let Some(name) = allowed else {
            ui.label(t(
                "A külső keresés ennél a fájlnál nem érhető el.",
                "External lookup unavailable for this file.",
            ));
            return;
        };
        ui.label(
            RichText::new(t("KÜLSŐ FORRÁSOK", "EXTERNAL SOURCES"))
                .color(CYAN)
                .monospace(),
        );
        ui.add(
            Label::new(format!(
                "{}    {name}",
                t(
                    "Csak ezt a fájlnevet kapja meg a File.net és a Neuber",
                    "Filename sent to File.net and Neuber"
                )
            ))
            .wrap(),
        );
        if self.looking.is_some() {
            ui.label(t("Keresés…", "Looking up…"));
        } else if ui
            .button(RichText::new(t("Leírások keresése", "Look up descriptions")).color(CYAN))
            .clicked()
        {
            self.result = None;
            let (send, recv) = mpsc::channel();
            self.looking = Some(recv);
            let ctx = ui.ctx().clone();
            let key = name.clone();
            std::thread::spawn(move || {
                let _ = send.send(apps::lookup(&key));
                ctx.request_repaint();
            });
        }
        ui.add(
            Label::new(
                RichText::new(t(
                    "Névegyezés alapján. Ez nem igazolja a konkrét fájl eredetét vagy biztonságát.",
                    "Name matches cannot establish a file's identity or safety.",
                ))
                .color(AMBER)
                .size(13.),
            )
            .wrap(),
        );
        if let Some(rows) = &self.result {
            for (source, row) in Source::ALL.into_iter().zip(rows) {
                ui.hyperlink_to(source.title(), source.url(&name));
                match row {
                    Ok(text) => {
                        ui.add(Label::new(text).wrap());
                    }
                    Err(reason) => {
                        ui.label(
                            RichText::new(t("Nincs elérhető leírás.", "No description available."))
                                .color(GREY),
                        )
                        .on_hover_text(reason);
                    }
                }
            }
        }
    }
}

impl App {
    pub(super) fn info_page(&mut self, ui: &mut Ui, r: Rect, data: &Snapshot) {
        let width = (r.width() * 0.32).min(375.);
        let input = ui.put(
            rect(r, 0., 0., width, 34.),
            TextEdit::singleline(&mut self.search)
                .hint_text(if self.english {
                    "Search name or PID"
                } else {
                    "Keresés név vagy PID alapján"
                })
                .margin(8),
        );
        if ui.input(|i| i.modifiers.command && i.key_pressed(Key::F)) {
            input.request_focus();
        }
        let filter = self.search.trim().trim_start_matches('=').to_lowercase();
        let mut rows: Vec<_> = data
            .raw
            .processes
            .iter()
            .filter(|p| {
                filter.is_empty()
                    || p.name.to_lowercase().contains(&filter)
                    || p.id.pid.to_string().contains(&filter)
            })
            .collect();
        rows.sort_unstable_by_key(|p| (&p.name, p.id.pid));
        let list = rect(r, 0., 43., width, r.height() - 49.);
        ui.scope_builder(UiBuilder::new().max_rect(list), |ui| {
            let mut scroll = ScrollArea::vertical().id_salt("app-list");
            if input.changed() {
                scroll = scroll.vertical_scroll_offset(0.);
            }
            scroll.show_rows(ui, 27., rows.len(), |ui, visible| {
                for i in visible {
                    let p = rows[i];
                    let selected = self.selected.as_ref().is_some_and(|s| s.id == p.id);
                    let button = Button::new(format!("{:>6}     {}", p.id.pid, p.name))
                        .selected(selected)
                        .truncate();
                    if ui.add_sized([ui.available_width(), 27.], button).clicked() {
                        self.selected = Some(Details {
                            id: p.id,
                            path: platform::path(p.id).map_err(|e| e.to_string()),
                        });
                    }
                }
            });
        });
        let panel = rect(r, width + 16., 0., r.width() - width - 16., r.height() - 5.);
        ui.painter().rect_filled(panel, 5, PANEL);
        let Some(d) = &self.selected else {
            text(
                ui,
                point(panel, 22., 34.),
                self.tr(
                    "Válassz egy alkalmazást a listáról.",
                    "Select an application.",
                ),
                16.,
                GREY,
            );
            return;
        };
        let Some(p) = data.find(d.id) else { return };
        let inner = panel.shrink(16.);
        ui.scope_builder(UiBuilder::new().max_rect(inner), |ui| {
            ScrollArea::vertical()
                .id_salt(("app-info", d.id))
                .show(ui, |ui| {
                    ui.set_width(inner.width() - 12.);
                    ui.spacing_mut().item_spacing.y = 7.;
                    ui.heading(format!("{}     /     PID {}", p.name, d.id.pid));
                    match &d.path {
                        Ok(path) => self.info.details(ui, path.clone(), d.id, self.english),
                        Err(msg) => {
                            ui.label(RichText::new(msg).color(GREY));
                        }
                    }
                });
        });
    }
}
