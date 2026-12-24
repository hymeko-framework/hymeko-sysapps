use super::*;
use crate::gpu;

#[derive(Default)]
pub(super) struct Units {
    feed: Option<gpu::Feed>,
    reading: Option<Result<gpu::Reading, String>>,
    device: usize,
}

impl Units {
    pub(super) fn new() -> Self {
        let mut result = Self::default();
        if std::env::args().nth(1).as_deref() == Some("--gpu") {
            result.device = std::env::args()
                .nth(2)
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or_default()
                .saturating_add(1);
        }
        result
    }

    pub(super) fn stop(&mut self) {
        self.feed = None;
        self.reading = None;
    }

    pub(super) fn draw(&mut self, ui: &mut Ui, r: Rect, data: &Snapshot, en: bool, frozen: bool) {
        let t = |hu, eng| if en { eng } else { hu };
        let feed = self
            .feed
            .get_or_insert_with(|| gpu::Feed::spawn(ui.ctx().clone()));
        if let Ok(reading) = feed.updates.try_recv()
            && !frozen
        {
            self.reading = Some(reading);
        }
        let w = r.width();
        if key(ui, rect(r, 0., 0., 92., 34.), "CPU", self.device == 0) {
            self.device = 0;
        }
        let devices = match &self.reading {
            Some(Ok(v)) => v.adapters.as_slice(),
            _ => &[],
        };
        let mut x = 105.;
        let btn_w = ((w - 110.) / devices.len().max(1) as f32 - 8.).min(309.);
        for (i, card) in devices.iter().enumerate() {
            let caption = card.name.replace("(R)", "").replace("NVIDIA GeForce ", "");
            if key(
                ui,
                rect(r, x, 0., btn_w, 34.),
                &format!("GPU {i}  ·  {caption}"),
                self.device == i + 1,
            ) {
                self.device = i + 1;
            }
            x += btn_w + 8.;
        }
        let status = match &self.reading {
            None => Some(t("GPU-mérés indul…", "Sampling GPU…")),
            Some(Err(e)) => Some(e.as_str()),
            Some(Ok(v)) if v.adapters.is_empty() => {
                Some(t("Nincs GPU-adat", "GPU counters unavailable"))
            }
            Some(Ok(v)) if !frozen && v.at.elapsed() > Duration::from_secs(3) => {
                Some(t("Elavult GPU-adat", "Stale GPU sample"))
            }
            _ => None,
        };
        if let Some(msg) = status {
            text(ui, point(r, x + 5., 17.), msg, 13., AMBER);
        }
        let gpu = self.device.checked_sub(1).and_then(|i| devices.get(i));
        if self.device != 0 && gpu.is_none() && !devices.is_empty() {
            self.device = 0;
        }
        let values: Vec<_> = if let Some(card) = gpu {
            card.engines
                .iter()
                .map(|(i, (kind, load))| (format!("{i:02}  {kind}"), *load))
                .collect()
        } else {
            data.loads
                .iter()
                .enumerate()
                .map(|(i, x)| (format!("CPU {i:02}"), *x))
                .collect()
        };
        if values.is_empty() {
            return;
        }
        let n = values.len();
        let top = values.iter().map(|(_, x)| *x).fold(0., f64::max);
        let caption = if gpu.is_some() {
            t("GPU-motorok", "GPU engines")
        } else {
            t("Logikai processzorok", "Logical processors")
        };
        text(
            ui,
            point(r, 0., 58.),
            format!("{caption}  ·  {n}"),
            16.,
            TEXT,
        );
        let aside = if gpu.is_some() {
            t(
                "Motoronkénti kihasználtság   /   1 s",
                "Utilization per engine   /   1 s",
            )
        } else {
            t(
                "Magonkénti kihasználtság",
                "Utilization per logical processor",
            )
        };
        text(ui, point(r, w * 0.49, 58.), aside, 15., GREY);
        mono(
            ui,
            point(r, w - 3., 58.),
            format!("MAX  {top:.1}%"),
            14.,
            AMBER,
            Align2::RIGHT_CENTER,
        );
        let area = rect(r, 0., 78., w, r.height() - 82.);
        let bars = rect(area, 0., 0., area.width() * 0.47, area.height());
        let dial = Rect::from_min_max(pos2(bars.right() + 20., area.top()), area.max);
        let centre = dial.center();
        let outer = (dial.width().min(dial.height()) * 0.5 - 24.).max(60.);
        let inner = outer * 0.35;
        let mut active = ui
            .ctx()
            .pointer_hover_pos()
            .and_then(|pos| sector_at(pos - centre, inner, outer + 20., n));
        let color = |value: f64| {
            if value > 85. {
                AMBER
            } else if value > 50. {
                MINT
            } else if gpu.is_some() {
                LILAC
            } else {
                CYAN
            }
        };
        ui.scope_builder(UiBuilder::new().max_rect(bars), |ui| {
            ScrollArea::vertical()
                .id_salt(("units", self.device))
                .show(ui, |ui| {
                    let width = ui.available_width() - 11.;
                    let step = (bars.height() / n as f32).max(17.);
                    let label_w = if gpu.is_some() { width * 0.43 } else { 72. };
                    let bar_w = width - label_w - 63.;
                    let height = (step * 0.45).clamp(7., 15.);
                    let (bounds, _) =
                        ui.allocate_exact_size(vec2(width, step * n as f32), Sense::hover());
                    for (i, (name, val)) in values.iter().enumerate() {
                        let row = rect(bounds, 0., step * i as f32, width, step);
                        if !ui.is_rect_visible(row) {
                            continue;
                        }
                        if ui.rect_contains_pointer(row) {
                            active = Some(i);
                        }
                        if active == Some(i) {
                            ui.painter().rect_filled(row, 3, EDGE);
                        }
                        mono(
                            ui,
                            row.left_center() + vec2(4., 0.),
                            name,
                            12.,
                            if active == Some(i) { TEXT } else { GREY },
                            Align2::LEFT_CENTER,
                        );
                        let bar = rect(row, label_w, (step - height) * 0.5, bar_w, height);
                        ui.painter().rect_filled(bar, 2, EDGE);
                        if *val > 0. {
                            ui.painter().rect_filled(
                                Rect::from_min_size(
                                    bar.min,
                                    vec2(bar_w * (*val as f32 / 100.), height),
                                ),
                                2,
                                color(*val),
                            );
                        }
                        mono(
                            ui,
                            row.right_center() - vec2(3., 0.),
                            format!("{val:.1}%"),
                            12.,
                            TEXT,
                            Align2::RIGHT_CENTER,
                        );
                    }
                });
        });

        // Each unit owns the same angle. The radius encodes its own 0..100%
        // scale, so independent engines never have to sum to 100%.
        let angle = std::f32::consts::TAU / n as f32;
        let gap = (2. / inner).min(angle * 0.12);
        let mut mesh = Mesh::default();
        for (i, (name, load)) in values.iter().enumerate() {
            let a = i as f32 * angle - std::f32::consts::FRAC_PI_2;
            let unit = Vec2::angled(a + angle * 0.5);
            let selected = active == Some(i);
            let steps = (128_f32 / n as f32).ceil().max(3.) as usize;
            let mut draw = |extent: f32, ink: Color32| {
                let start = mesh.vertices.len() as u32;
                for k in 0..=steps {
                    let v = Vec2::angled(a + gap * 0.5 + (angle - gap) * k as f32 / steps as f32);
                    mesh.colored_vertex(centre + v * inner, ink);
                    mesh.colored_vertex(centre + v * extent, ink);
                    if k > 0 {
                        let j = start + 2 * k as u32;
                        mesh.add_triangle(j - 2, j - 1, j);
                        mesh.add_triangle(j, j - 1, j + 1);
                    }
                }
            };
            draw(
                outer,
                if selected {
                    Color32::from_rgb(73, 98, 123)
                } else {
                    EDGE
                },
            );
            if *load > 0. {
                draw(
                    inner + (outer - inner) * (*load as f32 / 100.),
                    color(*load),
                );
            }
            let stride = (n as f32 * 21. / (std::f32::consts::TAU * (outer + 13.)))
                .ceil()
                .max(1.) as usize;
            if i % stride == 0 || selected {
                let number = if gpu.is_some() {
                    name.split_whitespace().next().unwrap_or(name).to_owned()
                } else {
                    format!("{i:02}")
                };
                mono(
                    ui,
                    centre + unit * (outer + 14.),
                    number,
                    12.,
                    if selected { TEXT } else { GREY },
                    Align2::CENTER_CENTER,
                );
            }
        }
        let painter = ui.painter();
        painter.add(Shape::mesh(mesh));
        for fraction in [0.25, 0.5, 0.75] {
            painter.circle_stroke(
                centre,
                inner + (outer - inner) * fraction,
                Stroke::new(1., BG.gamma_multiply(0.52)),
            );
        }
        let (label, value) = if let Some(i) = active {
            (
                values[i]
                    .0
                    .split_whitespace()
                    .take(1 + usize::from(gpu.is_none()))
                    .collect::<Vec<_>>()
                    .join(" "),
                values[i].1,
            )
        } else if gpu.is_some() {
            ("GPU MAX".to_string(), top)
        } else {
            ("CPU".to_string(), data.cpu.unwrap_or_default())
        };
        mono(
            ui,
            centre - vec2(0., 11.),
            label,
            12.,
            GREY,
            Align2::CENTER_CENTER,
        );
        mono(
            ui,
            centre + vec2(0., 11.),
            format!("{value:.1}%"),
            (inner * 0.35).clamp(13., 30.),
            color(value),
            Align2::CENTER_CENTER,
        );
    }
}

fn sector_at(offset: Vec2, inner: f32, outer: f32, n: usize) -> Option<usize> {
    if n == 0 || !(inner..=outer).contains(&offset.length()) {
        return None;
    }
    let turns = (offset.angle() / std::f32::consts::TAU + 0.25).rem_euclid(1.);
    Some(((turns * n as f32) as usize).min(n - 1))
}

#[test]
fn radial_hover_tracks_bar_order_clockwise() {
    for n in [1, 15, 16, 24, 64] {
        for i in 0..n {
            let a = ((i as f32 + 0.5) / n as f32 - 0.25) * std::f32::consts::TAU;
            assert_eq!(sector_at(Vec2::angled(a) * 64., 20., 90., n), Some(i));
        }
    }
    assert_eq!(sector_at(Vec2::ZERO, 20., 90., 24), None);
    assert_eq!(sector_at(vec2(96., 0.), 20., 90., 24), None);
}
