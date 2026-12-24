use super::*;

const COLORS: [Color32; 7] = [
    Color32::from_rgb(25, 118, 116),
    Color32::from_rgb(49, 87, 135),
    Color32::from_rgb(166, 84, 47),
    Color32::from_rgb(84, 74, 130),
    Color32::from_rgb(35, 98, 128),
    Color32::from_rgb(94, 103, 54),
    Color32::from_rgb(102, 68, 95),
];

// Split a sorted range at the mass nearest half its total. Only the
// longest axis is cut, so large items remain legible on narrow panels.
fn partition(items: &[(Option<Id>, u64)], r: Rect, tiles: &mut Vec<Rect>) {
    if items.is_empty() {
        return;
    }
    if items.len() == 1 {
        tiles.push(r);
        return;
    }
    let total = items.iter().map(|x| x.1 as f64).sum::<f64>();
    let mut prefix = 0.;
    let mut cut = 1;
    let mut best = total;
    let mut fraction = 0.5;
    for (i, item) in items.iter().enumerate().take(items.len() - 1) {
        prefix += item.1 as f64;
        let error = (total * 0.5 - prefix).abs();
        if error < best {
            cut = i + 1;
            best = error;
            fraction = (prefix / total) as f32;
        }
    }
    let (mut a, mut b) = (r, r);
    if r.width() >= r.height() {
        a.max.x = r.left() + r.width() * fraction;
        b.min.x = a.max.x;
    } else {
        a.max.y = r.top() + r.height() * fraction;
        b.min.y = a.max.y;
    }
    partition(&items[..cut], a, tiles);
    partition(&items[cut..], b, tiles);
}

#[derive(Default)]
pub(super) struct FolderMap {
    key: Option<(Id, bool)>,
    items: Vec<(Option<Id>, u64)>,
}

impl FolderMap {
    fn update(&mut self, tree: &Tree, folder: Id, logical: bool) {
        if self.key == Some((folder, logical)) {
            return;
        }
        self.key = Some((folder, logical));
        self.items.clear();
        let total = tree.nodes[folder].size(logical);
        // Only sort entries large enough for a tile. The list and scroll
        // position stay independent of the preview.
        for id in tree.nodes[folder].children() {
            let size = tree.nodes[id].size(logical);
            if size > 0 && share(size, total) >= 0.009 {
                self.items.push((Some(id), size));
            }
        }
        self.items
            .sort_unstable_by_key(|&(id, size)| (std::cmp::Reverse(size), id));
        self.items.truncate(16);
        let extra = self
            .items
            .iter()
            .fold(total, |rest, (_, size)| rest.saturating_sub(*size));
        if extra > 0 {
            self.items.push((None, extra));
        }
    }
}

impl Browser {
    pub(super) fn mapped_folder(&self) -> Id {
        let picked = &self.tree.nodes[self.picked];
        if picked.folder() {
            self.picked
        } else {
            picked.parent
        }
    }

    pub(super) fn treemap(&mut self, ui: &mut Ui, r: Rect) -> Option<Id> {
        let mut folder = self.mapped_folder();
        if folder != self.root
            && button(
                ui,
                box_at(r, r.width() - 95., 0., 95., 31.),
                "Alapnézet",
                false,
            )
        {
            self.picked = self.root;
            folder = self.root;
        }
        let title = box_at(r, 0., 0., r.width() - 100., 31.);
        if folder == self.root {
            clipped(ui, title, "Területtérkép", 16., TEXT);
            value(
                ui,
                at(r, r.width(), 15.),
                if self.logical { "LOGIKAI" } else { "FOGLALT" },
                12.,
                DIM,
            );
        } else {
            clipped(
                ui,
                title,
                format!(
                    "Területtérkép · {}",
                    self.tree.nodes[folder].name.to_string_lossy()
                ),
                15.,
                MINT,
            );
            ui.interact(title, ui.id().with("preview-folder"), Sense::hover())
                .on_hover_ui(|ui| {
                    ui.label(self.tree.path(folder).display().to_string());
                });
        }
        self.map.update(&self.tree, folder, self.logical);
        let items = &self.map.items;
        let total = self.tree.nodes[folder].size(self.logical);
        let mut tiles = vec![];
        let chart = box_at(r, 0., 39., r.width(), r.height() - 43.);
        partition(items, chart, &mut tiles);
        if items.is_empty() {
            label(ui, at(chart, 10., 35.), "Nincs mérhető méret", 15., DIM);
        }
        let mut enter = None;
        for (i, (&(id, size), tile)) in items.iter().zip(tiles).enumerate() {
            if tile.width() <= 3. || tile.height() <= 3. {
                continue;
            }
            let area = tile.shrink(1.5);
            let name = id.map_or_else(
                || "További elemek".into(),
                |x| self.tree.nodes[x].name.to_string_lossy(),
            );
            let response = ui.interact(area, ui.id().with(("map", folder, id)), Sense::click());
            let selected = id == Some(self.picked) || id.is_some() && self.hovered == id;
            let color = if id.is_none() {
                RULE
            } else {
                COLORS[i % COLORS.len()]
            };
            ui.painter().rect_filled(area, 4, color);
            if selected || response.hovered() {
                ui.painter()
                    .rect_stroke(area, 4, Stroke::new(2., MINT), StrokeKind::Inside);
            }
            if area.width() > 44. && area.height() > 19. {
                let tall = area.height() > 62.;
                clipped(
                    ui,
                    box_at(
                        area,
                        8.,
                        if tall { 8. } else { 0. },
                        area.width() - 15.,
                        if tall { 24. } else { area.height() },
                    ),
                    &name,
                    if tall { 15. } else { 12. },
                    Color32::WHITE,
                );
                if tall && area.width() > 90. {
                    clipped(
                        ui,
                        box_at(area, 8., 34., area.width() - 14., 20.),
                        bytes(size),
                        14.,
                        TEXT,
                    );
                }
            }
            if let Some(id) = id {
                if response.hovered() {
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    self.hovered = Some(id);
                }
                if response.clicked() {
                    self.picked = id;
                    if self.tree.nodes[id].folder() {
                        enter = Some(id);
                    }
                }
            }
            response.on_hover_text(format!(
                "{name}\n{}   ·   {:.2}%",
                bytes(size),
                100. * share(size, total)
            ));
        }
        enter
    }
}

#[test]
fn tile_area_matches_storage_even_in_narrow_panels() {
    let weights = [(Some(0), 11), (Some(1), 5), (Some(2), 3), (None, 1)];
    for size in [vec2(210., 700.), vec2(930., 160.)] {
        let r = Rect::from_min_size(pos2(7., 15.), size);
        let mut tiles = vec![];
        partition(&weights, r, &mut tiles);
        assert_eq!(tiles.len(), weights.len());
        for (idx, tile) in tiles.iter().enumerate() {
            assert!((tile.area() / r.area() - weights[idx].1 as f32 / 20.).abs() < 1e-5);
            for earlier in &tiles[..idx] {
                assert!(!earlier.intersect(*tile).is_positive());
            }
        }
    }
}
