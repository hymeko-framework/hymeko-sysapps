use super::*;
use crate::monitor::Process;
use std::cmp::Ordering;
use std::collections::HashMap;

#[derive(Clone, Copy, Default)]
struct Totals {
    count: u32,
    cpu: Option<f64>,
    resident: u64,
    io: Option<f64>,
    threads: u32,
}

impl Totals {
    fn add(&mut self, p: &Process) {
        self.count += 1;
        self.resident += p.resident;
        self.threads += p.threads;
        if let Some(value) = p.cpu {
            *self.cpu.get_or_insert(0.) += value;
        }
        if let Some(value) = p.io {
            *self.io.get_or_insert(0.) += value;
        }
    }
}

fn compare(a: &Process, b: &Process, column: Column, groups: &HashMap<&str, Totals>) -> Ordering {
    if !groups.is_empty() {
        let l = groups[a.name.as_str()];
        let r = groups[b.name.as_str()];
        return match column {
            Column::Image => a.name.cmp(&b.name),
            Column::Pid => l.count.cmp(&r.count),
            Column::Cpu => l.cpu.unwrap_or(-1.).total_cmp(&r.cpu.unwrap_or(-1.)),
            Column::Ram => l.resident.cmp(&r.resident),
            Column::Io => l.io.unwrap_or(-1.).total_cmp(&r.io.unwrap_or(-1.)),
            Column::Threads => l.threads.cmp(&r.threads),
        };
    }
    match column {
        Column::Image => a.name.cmp(&b.name),
        Column::Pid => a.id.pid.cmp(&b.id.pid),
        Column::Cpu => a.cpu.unwrap_or(-1.).total_cmp(&b.cpu.unwrap_or(-1.)),
        Column::Ram => a.resident.cmp(&b.resident),
        Column::Io => a.io.unwrap_or(-1.).total_cmp(&b.io.unwrap_or(-1.)),
        Column::Threads => a.threads.cmp(&b.threads),
    }
}

impl App {
    pub(super) fn process_table(&mut self, ui: &mut Ui, r: Rect, data: &Snapshot) {
        let w = r.width();
        let tree = self.page == Page::Tree;
        let hint = self.tr("Keresés név vagy PID alapján", "Search process name or PID");
        let input = ui.put(
            rect(r, 0., 0., 310., 33.),
            TextEdit::singleline(&mut self.search)
                .hint_text(hint)
                .margin(8)
                .font(FontId::proportional(14.)),
        );
        if ui.input(|i| i.modifiers.command && i.key_pressed(Key::F)) {
            input.request_focus();
        }
        let filter = self.search.trim().to_lowercase();
        let mut rows: Vec<usize> = data
            .raw
            .processes
            .iter()
            .enumerate()
            .filter(|(_, p)| {
                if let Some(name) = filter.strip_prefix('=') {
                    return p.name.to_lowercase() == name;
                }
                filter.is_empty()
                    || p.name.to_lowercase().contains(&filter)
                    || p.id.pid.to_string().contains(&filter)
            })
            .map(|(i, _)| i)
            .collect();
        text(
            ui,
            point(r, 328., 17.),
            format!("{} {}", rows.len(), self.tr("folyamat", "processes")),
            14.,
            GREY,
        );
        if !tree
            && key(
                ui,
                rect(r, w - 333., 0., 147., 33.),
                self.tr("Név szerint", "Group by name"),
                self.grouped,
            )
        {
            self.grouped = !self.grouped;
            self.selected = None;
        }
        let grouped = !tree && self.grouped;
        let mut groups = HashMap::<&str, Totals>::new();
        if grouped {
            rows.retain(|&i| {
                let p = &data.raw.processes[i];
                let total = groups.entry(&p.name).or_default();
                total.add(p);
                total.count == 1
            });
        }
        if tree
            && key(
                ui,
                rect(r, w - 333., 0., 147., 33.),
                self.tr("Mind kinyit", "Expand all"),
                false,
            )
        {
            self.collapsed.clear();
        }
        if key(
            ui,
            rect(r, w - 176., 0., 176., 33.),
            self.tr("Új feladat…", "Run new task…"),
            false,
        ) {
            // Let the OS handle executable selection and elevation prompts.
            if let Err(e) = platform::run_dialog() {
                self.notify(e.to_string(), RED);
            }
        }
        let mut grid = rect(r, 0., 47., w, r.height() - 53.);
        if !grouped
            && let Some(id) = self.selected.as_ref().map(|s| s.id)
            && let Some(proc) = data.find(id)
        {
            grid.max.x -= 292.;
            self.inspector(ui, rect(r, w - 280., 47., 280., grid.height()), proc, data);
        }
        let name_w = grid.width() - 410.;
        let columns = [
            (Column::Image, self.tr("Folyamat", "Process"), 0., name_w),
            (
                Column::Pid,
                if grouped {
                    self.tr("Db", "Count")
                } else {
                    "PID"
                },
                name_w,
                62.,
            ),
            (Column::Cpu, "CPU", name_w + 62., 74.),
            (
                Column::Ram,
                self.tr("Memória", "Memory"),
                name_w + 136.,
                96.,
            ),
            (Column::Io, "I/O", name_w + 232., 102.),
            (
                Column::Threads,
                self.tr("Szál", "Threads"),
                name_w + 334.,
                62.,
            ),
        ];
        ui.painter()
            .rect_filled(rect(grid, 0., 0., grid.width(), 33.), 4, PANEL);
        for (col, label, x, width) in columns {
            let header = rect(grid, x, 0., width, 33.);
            let active = self.sort == col;
            let response = ui
                .interact(header, ui.id().with(("column", col as u8)), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            if response.clicked() {
                self.descending = if active {
                    !self.descending
                } else {
                    col != Column::Image && col != Column::Pid
                };
                self.sort = col;
            }
            let caption = format!("{label}{}", if active { "    " } else { "" });
            if active {
                let center = pos2(
                    if x == 0. {
                        header.left() + 96.
                    } else {
                        header.right() - 10.
                    },
                    header.center().y,
                );
                let sign = if self.descending { 1. } else { -1. };
                ui.painter().add(Shape::convex_polygon(
                    vec![
                        center + vec2(-4., -sign * 2.),
                        center + vec2(4., -sign * 2.),
                        center + vec2(0., sign * 3.),
                    ],
                    CYAN,
                    Stroke::NONE,
                ));
            }
            ui.painter().text(
                if x == 0. {
                    header.left_center() + vec2(12., 0.)
                } else {
                    header.right_center() - vec2(6., 0.)
                },
                if x == 0. {
                    Align2::LEFT_CENTER
                } else {
                    Align2::RIGHT_CENTER
                },
                caption,
                FontId::proportional(13.),
                if active || response.hovered() {
                    CYAN
                } else {
                    GREY
                },
            );
        }
        let procs = &data.raw.processes;
        rows.sort_unstable_by(|&i, &j| {
            let (a, b) = (&procs[i], &procs[j]);
            let o = compare(a, b, self.sort, &groups);
            (if self.descending { o.reverse() } else { o }).then(a.id.pid.cmp(&b.id.pid))
        });
        let hierarchy = tree && filter.is_empty();
        let rows: Vec<_> = if hierarchy {
            data.tree(&rows, &self.collapsed)
        } else {
            rows.into_iter().map(|i| (i, 0)).collect()
        };
        let mut parents = HashSet::new();
        if hierarchy {
            for p in procs {
                if let Some(parent) = data.parent(p) {
                    parents.insert(parent.id);
                }
            }
        }
        let region = rect(grid, 0., 35., grid.width(), grid.height() - 35.);
        if rows.is_empty() {
            text(
                ui,
                point(region, 16., 42.),
                self.tr("Nincs találat", "No matching processes"),
                16.,
                GREY,
            );
        }
        ui.scope_builder(UiBuilder::new().max_rect(region), |ui| {
            ui.spacing_mut().item_spacing.y = 0.;
            let mut list = ScrollArea::vertical()
                .id_salt(("processes", tree, grouped))
                .auto_shrink([false, false]);
            if input.changed() {
                list = list.vertical_scroll_offset(0.);
            }
            list.show_rows(ui, 30., rows.len(), |ui, visible| {
                for row in visible {
                    let (i, depth) = rows[row];
                    let p = &procs[i];
                    let (area, _) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 30.), Sense::hover());
                    let y = area.center().y;
                    let chosen = !grouped && self.selected.as_ref().is_some_and(|s| s.id == p.id);
                    let row_stats = groups.get(p.name.as_str()).copied().unwrap_or_else(|| {
                        let mut total = Totals::default();
                        total.add(p);
                        total
                    });
                    let x = area.left() + 12. + (depth.min(7) as f32) * 14.;
                    let has_children = parents.contains(&p.id);
                    let body = if has_children {
                        Rect::from_min_max(pos2(x + 13., area.top()), area.max)
                    } else {
                        area
                    };
                    let click = ui
                        .interact(body, ui.id().with(("process", p.id)), Sense::click())
                        .on_hover_cursor(CursorIcon::PointingHand);
                    if chosen || click.hovered() || row % 2 == 0 {
                        ui.painter().rect_filled(
                            area,
                            2,
                            if chosen {
                                Color32::from_rgb(28, 66, 85)
                            } else if click.hovered() {
                                EDGE
                            } else {
                                ALT
                            },
                        );
                    }
                    if chosen {
                        ui.painter()
                            .rect_filled(rect(area, 0., 1., 3., 28.), 1, CYAN);
                    }
                    if has_children {
                        let toggle = Rect::from_center_size(pos2(x + 3., y), vec2(19., 26.));
                        if ui
                            .interact(toggle, ui.id().with(("toggle", p.id)), Sense::click())
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .clicked()
                            && !self.collapsed.remove(&p.id)
                        {
                            self.collapsed.insert(p.id);
                        }
                        mono(
                            ui,
                            toggle.center(),
                            if self.collapsed.contains(&p.id) {
                                "+"
                            } else {
                                "−"
                            },
                            16.,
                            CYAN,
                            Align2::CENTER_CENTER,
                        );
                    }
                    let name_rect = rect(area, 0., 0., name_w - 3., 30.);
                    ui.painter()
                        .with_clip_rect(ui.clip_rect().intersect(name_rect))
                        .text(
                            pos2(x + if hierarchy { 15. } else { 0. }, y),
                            Align2::LEFT_CENTER,
                            &p.name,
                            FontId::proportional(14.),
                            if p.id.pid == std::process::id() {
                                CYAN
                            } else {
                                TEXT
                            },
                        );
                    let right = area.left() + name_w;
                    let cell = |offset: f32, label: String, ink| {
                        mono(
                            ui,
                            pos2(right + offset - 6., y),
                            label,
                            13.,
                            ink,
                            Align2::RIGHT_CENTER,
                        )
                    };
                    cell(
                        62.,
                        if grouped { row_stats.count } else { p.id.pid }.to_string(),
                        GREY,
                    );
                    let cpu = row_stats.cpu.unwrap_or_default();
                    if cpu > 0. {
                        ui.painter().rect_filled(
                            rect(
                                area,
                                name_w + 65.,
                                3.,
                                66. * (cpu as f32 / 10.).min(1.),
                                24.,
                            ),
                            2,
                            CYAN.gamma_multiply(0.14),
                        );
                    }
                    cell(
                        136.,
                        percent(row_stats.cpu),
                        if cpu > 3. {
                            AMBER
                        } else if cpu > 0.05 {
                            CYAN
                        } else {
                            GREY
                        },
                    );
                    cell(232., mb(row_stats.resident), TEXT);
                    cell(
                        334.,
                        row_stats.io.map_or_else(|| "—".into(), rate),
                        if row_stats.io.unwrap_or_default() > 1048576. {
                            MINT
                        } else {
                            GREY
                        },
                    );
                    cell(396., row_stats.threads.to_string(), GREY);
                    if click.clicked() && grouped {
                        self.grouped = false;
                        self.selected = None;
                        self.search = format!("={}", p.name);
                    } else if click.clicked() {
                        self.selected = if chosen {
                            None
                        } else {
                            Some(Details {
                                id: p.id,
                                path: platform::path(p.id).map_err(|e| e.to_string()),
                            })
                        };
                    }
                    click.on_hover_text(&p.name);
                }
            });
        });
    }

    fn inspector(&mut self, ui: &mut Ui, r: Rect, p: &Process, data: &Snapshot) {
        ui.painter().rect_filled(r, 5, PANEL);
        if key(ui, rect(r, r.width() - 43., 7., 35., 30.), "×", false) {
            self.selected = None;
            return;
        }
        mono(
            ui,
            point(r, 14., 23.),
            format!("PID {}", p.id.pid),
            14.,
            CYAN,
            Align2::LEFT_CENTER,
        );
        let info = rect(r, 13., 47., r.width() - 26., r.height() - 54.);
        ui.scope_builder(UiBuilder::new().max_rect(info), |ui| {
            ScrollArea::vertical()
                .id_salt(("details", p.id))
                .show(ui, |ui| {
                    ui.set_width(info.width() - 9.);
                    ui.add(Label::new(RichText::new(&p.name).size(18.).strong()).wrap());
                    if ui.button(self.tr("Alkalmazásinfó…", "App info…")).clicked() {
                        self.page = Page::Info;
                    }
                    let parent = data
                        .parent(p)
                        .map_or_else(|| "—".into(), |q| format!("{}  ({})", q.name, q.id.pid));
                    ui.add(
                        Label::new(
                            RichText::new(format!("{}  {parent}", self.tr("Szülő", "Parent")))
                                .size(13.)
                                .color(GREY),
                        )
                        .wrap(),
                    );
                    ui.separator();
                    let cores = p.cpu.map(|cpu| cpu * data.raw.cores.len() as f64 / 100.);
                    for (title, value) in [
                        ("CPU", percent(p.cpu)),
                        (
                            self.tr("Maghasználat", "Core equivalents"),
                            cores.map_or_else(|| "—".to_string(), |x| format!("{x:.2}")),
                        ),
                        (
                            self.tr("CPU-idő", "CPU time"),
                            format!("{:.1} s", p.cpu_time as f64 / 1e7),
                        ),
                        (self.tr("Munkakészlet", "Working set"), mb(p.resident)),
                        (self.tr("Privát memória", "Private bytes"), mb(p.private)),
                        (self.tr("Szálak", "Threads"), p.threads.to_string()),
                        (self.tr("Fogantyúk", "Handles"), p.handles.to_string()),
                        ("I/O", p.io.map_or_else(|| "—".into(), rate)),
                    ] {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(title).color(GREY));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.monospace(value);
                            });
                        });
                    }
                    ui.separator();
                    let path = &self.selected.as_ref().unwrap().path;
                    let location = path
                        .as_ref()
                        .map_or_else(|e| e.clone(), |file| file.display().to_string());
                    ui.add(Label::new(RichText::new(location).size(12.).color(GREY)).wrap());
                    if let Ok(file) = path
                        && ui
                            .button(self.tr("Fájl helye", "Show in Explorer"))
                            .clicked()
                    {
                        let mut arg = std::ffi::OsString::from("/select,");
                        arg.push(file);
                        if let Err(e) = std::process::Command::new("explorer.exe").arg(arg).spawn()
                        {
                            self.notify(e.to_string(), RED);
                        }
                    }
                    ui.add_space(8.);
                    let enabled = !self.frozen
                        && self.error.is_none()
                        && data.raw.at.elapsed() <= self.period * 3
                        && platform::permitted(p.id, p.session);
                    for (force, name, color) in [
                        (false, self.tr("Bezárás kérése", "Request close"), CYAN),
                        (
                            true,
                            self.tr("Kényszerített leállítás", "Force end task"),
                            RED,
                        ),
                    ] {
                        if ui
                            .add_enabled(
                                enabled,
                                Button::new(RichText::new(name).color(color))
                                    .min_size(vec2(info.width() - 12., 31.)),
                            )
                            .clicked()
                        {
                            self.confirm = Some(Confirmation {
                                id: p.id,
                                name: p.name.clone(),
                                force,
                            });
                        }
                    }
                });
        });
    }
}
