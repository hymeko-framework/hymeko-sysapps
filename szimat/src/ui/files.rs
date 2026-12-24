use super::*;

impl Browser {
    fn jump_back(&mut self, ctx: &Context) {
        if self.page != Page::Tree || !self.query.is_empty() {
            self.query.clear();
            self.page = Page::Tree;
            self.rebuild(ctx, true);
        } else if self.mapped_folder() != self.root {
            self.picked = self.root;
        } else if let Some(id) = self.history.pop() {
            self.enter(ctx, id, false)
        } else {
            self.enter(ctx, self.tree.nodes[self.root].parent, false)
        }
    }

    pub(super) fn draw(&mut self, ui: &mut Ui, r: Rect, notice: &mut Option<String>) {
        let w = r.width();
        let ctx = ui.ctx().clone();
        if let Some(receiver) = &self.pending
            && let Ok(ids) = receiver.try_recv()
        {
            self.rows = ids.into_iter().map(|i| (i, 0)).collect();
            self.pending = None;
            self.reset_scroll = true;
        }
        if button(ui, box_at(r, 0., 0., 79., 34.), "Vissza", false)
            || ctx.input(|i| i.key_pressed(Key::Escape))
        {
            self.jump_back(&ctx);
        }
        if button(ui, box_at(r, 86., 0., 88., 34.), "Szülő", false) {
            self.enter(&ctx, self.tree.nodes[self.root].parent, true);
        }
        let current = self.tree.path(self.root);
        let location = box_at(r, 190., 0., w - 460., 34.);
        clipped(ui, location, current.display(), 17., TEXT);
        ui.interact(location, ui.id().with("folder-hint"), Sense::hover())
            .on_hover_text(current.display().to_string());
        for (idx, (mode, title)) in [(false, "Foglalt hely"), (true, "Fájlméret")]
            .into_iter()
            .enumerate()
        {
            if button(
                ui,
                box_at(r, w - 257. + idx as f32 * 131., 0., 125., 34.),
                title,
                self.logical == mode,
            ) && self.logical != mode
            {
                self.logical = mode;
                self.rebuild(&ctx, true);
            }
        }
        let root = &self.tree.nodes[self.root];
        let half = (w - 30.) * 0.25;
        for (i, (caption, n, ink)) in [
            ("FOGLALT HELY", bytes(root.allocated), MINT),
            ("LOGIKAI MÉRET", bytes(root.logical), TEXT),
            ("FÁJLÚTVONALAK", root.files.to_string(), GOLD),
            (
                "KIHAGYVA / HIBA",
                root.skipped.to_string(),
                if root.skipped > 0 { WARN } else { DIM },
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let tile = box_at(r, i as f32 * (half + 10.), 49., half, 69.);
            ui.painter().rect_filled(tile, 6, TILE);
            label(ui, at(tile, 14., 18.), caption, 12., DIM);
            label(ui, at(tile, 14., 44.), n, 21., ink);
        }
        let left = (w * 0.61).max(626.);
        let table = box_at(r, 0., 134., left, r.height() - 216.);
        let chart = box_at(r, left + 22., 134., w - left - 22., r.height() - 216.);
        self.hovered = None;
        self.list(ui, table);
        if let Some(id) = self.treemap(ui, chart) {
            self.enter(&ctx, id, true);
        }
        let detail = box_at(r, 0., r.height() - 72., w, 72.);
        let node = &self.tree.nodes[self.picked];
        let path = self.tree.path(self.picked);
        ui.painter().rect_filled(detail, 6, TILE);
        let file = box_at(detail, 12., 6., w - 323., 28.);
        clipped(ui, file, path.display(), 15., TEXT);
        ui.interact(file, ui.id().with("detail-hint"), Sense::hover())
            .on_hover_text(path.display().to_string());
        let kind = match &node.kind {
            Kind::Unreadable(e) => e.clone(),
            Kind::Reparse => "Kihagyva: átirányítás vagy felhőbeli bejegyzés".into(),
            Kind::Link(other) => {
                format!("Már elszámolva itt: {}", self.tree.path(*other).display())
            }
            Kind::Folder(_) => format!(
                "{} elem   ·   {} fájl   ·   {} foglalt   ·   {} logikai",
                node.children().len(),
                node.files,
                bytes(node.allocated),
                bytes(node.logical)
            ),
            Kind::File => format!(
                "{} foglalt   ·   {} logikai",
                bytes(node.allocated),
                bytes(node.logical)
            ),
        };
        clipped(ui, box_at(detail, 12., 34., w - 323., 28.), kind, 13., DIM);
        if button(
            ui,
            box_at(detail, w - 306., 16., 145., 38.),
            "Útvonal másolása",
            false,
        ) {
            ctx.copy_text(path.to_string_lossy().into_owned());
            *notice = Some("Az útvonal a vágólapon van.".into());
        }
        if button(
            ui,
            box_at(detail, w - 151., 16., 139., 38.),
            "Intéző",
            false,
        ) {
            let mut cmd = std::process::Command::new("explorer.exe");
            if path.parent().is_some() {
                cmd.arg("/select,");
            }
            if let Err(e) = cmd.arg(path).spawn() {
                *notice = Some(e.to_string());
            }
        }
    }

    fn list(&mut self, ui: &mut Ui, r: Rect) {
        let w = r.width();
        for (idx, (mode, title, width)) in [
            (Page::Tree, "Mappafa", 106.),
            (Page::Files, "Nagy fájlok", 113.),
            (Page::Skips, "Kihagyott", 109.),
        ]
        .into_iter()
        .enumerate()
        {
            let x = [0., 112., 231.][idx];
            if button(ui, box_at(r, x, 0., width, 34.), title, self.page == mode) {
                self.page = mode;
                self.query.clear();
                self.rebuild(ui.ctx(), true);
            }
        }
        let edit = ui.put(
            box_at(r, 350., 0., w - 401., 34.),
            TextEdit::singleline(&mut self.query)
                .hint_text("Keresés a teljes ágban")
                .margin(8),
        );
        if ui.input(|i| i.modifiers.command && i.key_pressed(Key::F)) {
            edit.request_focus();
        }
        if button(
            ui,
            box_at(r, w - 44., 0., 44., 34.),
            "OK",
            self.page == Page::Search,
        ) || edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
        {
            self.page = if self.query.trim().is_empty() {
                Page::Tree
            } else {
                Page::Search
            };
            self.rebuild(ui.ctx(), true);
        }
        let tree = self.page == Page::Tree;
        let head = box_at(r, 0., 45., w, 31.);
        ui.painter().rect_filled(head, 4, TILE);
        label(
            ui,
            at(head, 11., 15.),
            if tree {
                "Név"
            } else if self.page == Page::Skips {
                "Kihagyott útvonalak · legfeljebb 1000"
            } else {
                "Találatok méret szerint · legfeljebb 1000"
            },
            13.,
            DIM,
        );
        let name_w = w - 274.;
        label(ui, at(head, name_w + 1., 15.), "Arány", 13., DIM);
        value(
            ui,
            at(head, w - 18., 15.),
            if self.logical { "Méret" } else { "Foglalt" },
            12.,
            DIM,
        );
        let zone = box_at(r, 0., 78., w, r.height() - 80.);
        if self.rows.is_empty() {
            label(
                ui,
                at(zone, 12., 36.),
                if self.pending.is_some() {
                    "Keresés…"
                } else if tree {
                    "Üres mappa"
                } else {
                    "Nincs találat"
                },
                15.,
                DIM,
            );
            return;
        }
        let total = self.tree.nodes[self.root].size(self.logical);
        let mut open = None;
        let mut toggle = None;
        ui.scope_builder(UiBuilder::new().max_rect(zone), |ui| {
            ui.spacing_mut().item_spacing.y = 0.;
            let mut scroll = ScrollArea::vertical()
                .id_salt("entries")
                .auto_shrink([false, false]);
            if self.reset_scroll {
                scroll = scroll.vertical_scroll_offset(0.);
                self.reset_scroll = false;
            }
            scroll.show_rows(ui, 32., self.rows.len(), |ui, visible| {
                for index in visible {
                    let (id, level) = self.rows[index];
                    let item = &self.tree.nodes[id];
                    let (area, _) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 32.), Sense::hover());
                    let y = area.center().y;
                    let x = area.left() + 15. + level.min(12) as f32 * 14.;
                    let has_arrow = tree && !item.children().is_empty();
                    let active = if has_arrow {
                        Rect::from_min_max(pos2(x + 12., area.top()), area.max)
                    } else {
                        area
                    };
                    let click = ui
                        .interact(active, ui.id().with(("entry", id)), Sense::click())
                        .on_hover_cursor(CursorIcon::PointingHand);
                    if click.hovered() {
                        self.hovered = Some(id);
                    }
                    if self.picked == id || click.hovered() || index % 2 == 0 {
                        ui.painter().rect_filled(
                            area,
                            2,
                            if self.picked == id {
                                Color32::from_rgb(19, 61, 65)
                            } else if click.hovered() {
                                RULE
                            } else {
                                Color32::from_rgb(16, 28, 40)
                            },
                        );
                    }
                    if has_arrow {
                        let marker = pos2(x, y);
                        let hit = Rect::from_center_size(marker, vec2(22., 30.));
                        if ui
                            .interact(hit, ui.id().with(("fold", id)), Sense::click())
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .clicked()
                        {
                            toggle = Some(id);
                        }
                        let offsets = if self.opened.contains(&id) {
                            [(-5., -3.), (5., -3.), (0., 4.)]
                        } else {
                            [(-3., -5.), (4., 0.), (-3., 5.)]
                        };
                        ui.painter().add(Shape::convex_polygon(
                            offsets.map(|(x, y)| marker + vec2(x, y)).to_vec(),
                            DIM,
                            Stroke::NONE,
                        ));
                    }
                    let color = match item.kind {
                        Kind::Folder(_) => GOLD,
                        Kind::File => DIM,
                        Kind::Link(_) => MINT,
                        _ => WARN,
                    };
                    let icon = Rect::from_min_size(pos2(x + 12., y - 5.), vec2(14., 11.));
                    if item.folder() {
                        ui.painter()
                            .rect_filled(box_at(icon, 0., -3., 7., 6.), 1, color);
                        ui.painter().rect_filled(icon, 2, color);
                    } else {
                        ui.painter().rect_stroke(
                            icon,
                            2,
                            Stroke::new(1.4, color),
                            StrokeKind::Inside,
                        );
                    }
                    let title = if tree {
                        item.name.to_string_lossy().into_owned()
                    } else {
                        self.tree
                            .path(id)
                            .strip_prefix(self.tree.path(self.root))
                            .unwrap_or_else(|_| std::path::Path::new(&item.name))
                            .display()
                            .to_string()
                    };
                    let start = x + 35.;
                    clipped(
                        ui,
                        Rect::from_min_max(
                            pos2(start, area.top()),
                            pos2(r.left() + name_w - 10., area.bottom()),
                        ),
                        title,
                        14.,
                        TEXT,
                    );
                    let size = item.size(self.logical);
                    let fraction = share(size, total);
                    let bar = Rect::from_min_size(pos2(r.left() + name_w, y - 3.5), vec2(82., 7.));
                    if self.page != Page::Skips {
                        ui.painter().rect_filled(bar, 3, RULE);
                        if fraction > 0. {
                            ui.painter().rect_filled(
                                Rect::from_min_size(bar.min, vec2((82. * fraction).max(1.), 7.)),
                                3,
                                if fraction > 0.5 { GOLD } else { MINT },
                            );
                        }
                        value(
                            ui,
                            pos2(r.right() - 128., y),
                            format!("{:.1}%", fraction * 100.),
                            12.,
                            DIM,
                        );
                    }
                    let size_text = match item.kind {
                        Kind::Reparse => "ÁTIRÁNYÍTÁS".into(),
                        Kind::Unreadable(_) => "HIBA".into(),
                        Kind::Link(_) if !self.logical => "LINK".into(),
                        _ => bytes(size),
                    };
                    value(
                        ui,
                        pos2(r.right() - 17., y),
                        size_text,
                        13.,
                        if item.skipped > 0 { WARN } else { TEXT },
                    );
                    if click.clicked() {
                        self.picked = id;
                    }
                    if click.double_clicked() {
                        if item.folder() {
                            open = Some(id);
                        } else if let Kind::Link(owner) = item.kind {
                            self.picked = owner;
                        }
                    }
                    click.on_hover_ui(|ui| {
                        ui.label(self.tree.path(id).display().to_string());
                    });
                }
            });
        });
        if let Some(id) = open {
            self.enter(ui.ctx(), id, true);
        } else if let Some(id) = toggle {
            if !self.opened.remove(&id) {
                self.opened.insert(id);
            }
            self.rebuild(ui.ctx(), false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use szimat::tree::Node;

    #[test]
    fn arrow_expands_and_map_enters_the_same_branch() {
        let ctx = Context::default();
        let node = |name: &str, parent, kind| Node {
            name: name.into(),
            parent,
            kind,
            allocated: 100,
            logical: 100,
            files: 1,
            skipped: 0,
        };
        let mut b = Browser::new(
            Tree {
                root: PathBuf::from("demo"),
                nodes: vec![
                    node("demo", 0, Kind::Folder(1..2)),
                    node("work", 0, Kind::Folder(2..3)),
                    node("file.bin", 1, Kind::File),
                ],
                folders: 2,
                duplicates: 0,
                estimates: 0,
                duration: Duration::ZERO,
            },
            &ctx,
        );
        let draw = |b: &mut Browser, events| {
            let screen = Rect::from_min_size(Pos2::ZERO, vec2(1230., 808.));
            let input = RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                b.draw(ui, box_at(screen, 18., 102., 1194., 655.), &mut None)
            });
            out.textures_delta.clear();
        };
        let click = |b: &mut Browser, pos| {
            for pressed in [true, false] {
                draw(
                    b,
                    vec![
                        Event::PointerMoved(pos),
                        Event::PointerButton {
                            pos,
                            button: PointerButton::Primary,
                            pressed,
                            modifiers: Modifiers::NONE,
                        },
                    ],
                );
            }
        };
        draw(&mut b, vec![]);
        assert_eq!(b.rows, [(1, 0)]);
        click(&mut b, pos2(33., 330.));
        assert_eq!(b.rows, [(1, 0), (2, 1)]);
        click(&mut b, pos2(900., 400.));
        assert_eq!(b.root, 1);
        assert_eq!(b.rows, [(2, 0)]);
        click(&mut b, pos2(58., 117.));
        assert_eq!(b.root, 0);

        // A single row click changes only the preview. The same rectangle
        // now selects the child file instead of navigating into the folder.
        click(&mut b, pos2(33., 330.));
        click(&mut b, pos2(147., 330.));
        assert_eq!(b.mapped_folder(), 1);
        assert_eq!(b.root, 0);
        assert_eq!(b.rows, [(1, 0), (2, 1)]);
        click(&mut b, pos2(900., 400.));
        assert_eq!(b.picked, 2);
        assert_eq!(b.mapped_folder(), 1);
        assert_eq!(b.root, 0);
        click(&mut b, pos2(1165., 251.));
        assert_eq!(b.mapped_folder(), 0);
        assert_eq!(b.rows, [(1, 0), (2, 1)]);
    }
}
