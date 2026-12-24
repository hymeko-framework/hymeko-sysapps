use super::*;

impl App {
    fn plot(&self, ui: &Ui, r: Rect, color: Color32, limit: f64, value: impl Fn(&History) -> f64) {
        let painter = ui.painter();
        for i in 1..4 {
            let y = r.top() + i as f32 * r.height() / 4.;
            painter.hline(r.x_range(), y, Stroke::new(0.7, EDGE));
        }
        let Some(end) = self.history.back() else {
            return;
        };
        let points: Vec<_> = self
            .history
            .iter()
            .map(|h| {
                let x = (1. - end.at.duration_since(h.at).as_secs_f32() / 60.).clamp(0., 1.);
                let y = (value(h) / limit).clamp(0., 1.) as f32;
                point(r, r.width() * x, r.height() * (1. - y))
            })
            .collect();
        if let Some(last) = points.last() {
            painter.circle_filled(*last, 2.4, color);
        }
        if points.len() > 1 {
            let mut fill = Mesh::default();
            for (i, &p) in points.iter().enumerate() {
                fill.colored_vertex(p, color.gamma_multiply(0.22));
                fill.colored_vertex(pos2(p.x, r.bottom()), Color32::TRANSPARENT);
                if i > 0 {
                    let k = i as u32 * 2;
                    fill.add_triangle(k - 2, k - 1, k);
                    fill.add_triangle(k - 1, k + 1, k);
                }
            }
            painter.add(Shape::mesh(fill));
            painter.add(Shape::line(points, Stroke::new(1.7, color)));
        }
    }

    pub(super) fn metrics(&mut self, ui: &mut Ui, r: Rect, data: &Snapshot) {
        let width = (r.width() - 30.) / 4.;
        let io_peak = self.history.iter().map(|h| h.io).fold(1_048_576., f64::max);
        let max_jobs = self.history.iter().map(|h| h.processes).max().unwrap_or(1) as f64;
        for (i, (title, label, color)) in [
            ("CPU", percent(data.cpu), CYAN),
            (
                self.tr("MEMÓRIA", "MEMORY"),
                format!("{:.1}%", data.memory_pct()),
                LILAC,
            ),
            (
                self.tr("FOLYAMAT I/O", "PROCESS I/O"),
                if data.cpu.is_some() {
                    rate(data.io)
                } else {
                    "—".into()
                },
                MINT,
            ),
            (
                self.tr("FOLYAMATOK", "PROCESSES"),
                data.index.len().to_string(),
                AMBER,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let area = rect(r, i as f32 * (width + 10.), 0., width, r.height());
            let response = ui
                .interact(area, ui.id().with(("kpi", i)), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            if response.clicked() {
                self.page = if i == 0 { Page::Load } else { Page::List };
                self.sort = match i {
                    1 => Column::Ram,
                    2 => Column::Io,
                    _ => Column::Cpu,
                };
                self.descending = true;
            }
            ui.painter().rect_filled(area, 6, PANEL);
            if response.hovered() {
                ui.painter()
                    .rect_stroke(area, 6, Stroke::new(1., color), StrokeKind::Inside);
            }
            mono(
                ui,
                point(area, 15., 19.),
                title,
                12.,
                color,
                Align2::LEFT_CENTER,
            );
            mono(
                ui,
                point(area, 14., 48.),
                label,
                24.,
                TEXT,
                Align2::LEFT_CENTER,
            );
            if i == 1 && width > 250. {
                mono(
                    ui,
                    point(area, width - 12., 48.),
                    format!(
                        "{:.1}/{:.1} GB",
                        data.raw.used as f64 / 1073741824.,
                        data.raw.physical as f64 / 1073741824.
                    ),
                    12.,
                    GREY,
                    Align2::RIGHT_CENTER,
                );
            }
            let plot = rect(area, 9., 68., width - 18., 31.);
            match i {
                0 => self.plot(ui, plot, color, 100., |h| h.cpu),
                1 => self.plot(ui, plot, color, 100., |h| h.ram),
                2 => self.plot(ui, plot, color, io_peak, |h| h.io),
                _ => self.plot(ui, plot, color, max_jobs * 1.1, |h| h.processes as f64),
            }
        }
    }

    pub(super) fn performance(&self, ui: &mut Ui, r: Rect, data: &Snapshot) {
        let n = data.loads.len();
        let columns = ((r.width() + 10.) / 174.).floor().max(3.) as usize;
        let rows = n.div_ceil(columns).max(1);
        let cell_w = (r.width() - 12.) / columns as f32;
        let cell_h = ((r.height() - 54.) / rows as f32).clamp(78., 165.);
        text(
            ui,
            point(r, 0., 15.),
            self.tr(
                "Logikai processzorok   /   60 s",
                "Logical processors   /   60 s",
            ),
            17.,
            TEXT,
        );
        let threads: u32 = data.raw.processes.iter().map(|p| p.threads).sum();
        let handles: u32 = data.raw.processes.iter().map(|p| p.handles).sum();
        mono(
            ui,
            point(r, r.width() - 4., 15.),
            format!(
                "{threads} {}    {handles} {}",
                self.tr("szál", "threads"),
                self.tr("fogantyú", "handles")
            ),
            13.,
            GREY,
            Align2::RIGHT_CENTER,
        );
        let area = rect(r, 0., 45., r.width(), r.height() - 47.);
        ui.scope_builder(UiBuilder::new().max_rect(area), |ui| {
            ScrollArea::vertical().id_salt("cores").show(ui, |ui| {
                let (canvas, _) = ui.allocate_exact_size(
                    vec2(ui.available_width(), rows as f32 * cell_h),
                    Sense::hover(),
                );
                for (i, &load) in data.loads.iter().enumerate() {
                    let cell = rect(
                        canvas,
                        (i % columns) as f32 * cell_w,
                        (i / columns) as f32 * cell_h,
                        cell_w - 7.,
                        cell_h - 7.,
                    );
                    if !ui.is_rect_visible(cell) {
                        continue;
                    }
                    let color = if load > 85. { AMBER } else { CYAN };
                    ui.painter().rect_filled(cell, 4, PANEL);
                    mono(
                        ui,
                        point(cell, 10., 18.),
                        format!("CPU {i:02}"),
                        13.,
                        GREY,
                        Align2::LEFT_CENTER,
                    );
                    mono(
                        ui,
                        point(cell, cell.width() - 9., 18.),
                        percent(Some(load)),
                        14.,
                        color,
                        Align2::RIGHT_CENTER,
                    );
                    let graph = rect(cell, 9., 34., cell.width() - 18., cell.height() - 43.);
                    self.plot(ui, graph, color, 100., |h| {
                        h.cores.get(i).copied().unwrap_or_default()
                    });
                }
            });
        });
    }
}
