use crate::{
    monitor::{Feed, Id, Snapshot},
    patterns, platform,
};
use eframe::egui::{self, *};
use std::collections::{HashSet, VecDeque};
use std::sync::{Arc, mpsc};
use std::time::Duration;

mod charts;
mod config;
mod info;
mod table;
#[cfg(test)]
mod tests;
mod units;

const BG: Color32 = Color32::from_rgb(12, 18, 26);
const PANEL: Color32 = Color32::from_rgb(21, 31, 43);
const ALT: Color32 = Color32::from_rgb(17, 26, 37);
const EDGE: Color32 = Color32::from_rgb(44, 59, 76);
const TEXT: Color32 = Color32::from_rgb(226, 235, 247);
const GREY: Color32 = Color32::from_rgb(151, 173, 196);
const CYAN: Color32 = Color32::from_rgb(91, 212, 239);
const MINT: Color32 = Color32::from_rgb(94, 222, 174);
const LILAC: Color32 = Color32::from_rgb(187, 157, 251);
const AMBER: Color32 = Color32::from_rgb(255, 191, 97);
const RED: Color32 = Color32::from_rgb(255, 120, 112);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    List,
    Tree,
    Load,
    Pattern,
    Units,
    Info,
    System,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Column {
    Image,
    Pid,
    Cpu,
    Ram,
    Io,
    Threads,
}

struct History {
    cpu: f64,
    ram: f64,
    io: f64,
    processes: usize,
    cores: Vec<f64>,
    at: std::time::Instant,
}
struct Details {
    id: Id,
    path: Result<std::path::PathBuf, String>,
}
struct Confirmation {
    id: Id,
    name: String,
    force: bool,
}

struct App {
    feed: Feed,
    snapshot: Option<Arc<Snapshot>>,
    history: VecDeque<History>,
    error: Option<String>,
    period: Duration,
    frozen: bool,
    page: Page,
    english: bool,
    search: String,
    grouped: bool,
    sort: Column,
    descending: bool,
    collapsed: HashSet<Id>,
    selected: Option<Details>,
    confirm: Option<Confirmation>,
    notice: Option<(String, Color32, std::time::Instant)>,
    analysis: Option<patterns::Analysis>,
    pending: Option<mpsc::Receiver<patterns::Analysis>>,
    rule: String,
    units: units::Units,
    info: info::Info,
    config: config::Panel,
}

fn point(r: Rect, x: f32, y: f32) -> Pos2 {
    r.min + vec2(x, y)
}
fn rect(r: Rect, x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(point(r, x, y), vec2(w, h))
}
fn text(ui: &Ui, pos: Pos2, label: impl ToString, size: f32, color: Color32) {
    ui.painter().text(
        pos,
        Align2::LEFT_CENTER,
        label.to_string(),
        FontId::proportional(size),
        color,
    );
}
fn mono(ui: &Ui, pos: Pos2, label: impl ToString, size: f32, color: Color32, align: Align2) {
    ui.painter().text(
        pos,
        align,
        label.to_string(),
        FontId::monospace(size),
        color,
    );
}
fn key(ui: &mut Ui, r: Rect, name: &str, on: bool) -> bool {
    ui.put(
        r,
        Button::new(
            RichText::new(name)
                .size(14.)
                .color(if on { CYAN } else { TEXT }),
        )
        .fill(if on {
            Color32::from_rgb(24, 56, 70)
        } else {
            PANEL
        })
        .stroke(Stroke::new(1., if on { CYAN } else { EDGE }))
        .corner_radius(5),
    )
    .clicked()
}
fn mb(n: u64) -> String {
    format!("{:.1} MB", n as f64 / 1048576.)
}
fn rate(n: f64) -> String {
    if n >= 1048576. {
        format!("{:.1} MB/s", n / 1048576.)
    } else {
        format!("{:.0} KB/s", n / 1024.)
    }
}
fn percent(n: Option<f64>) -> String {
    n.map_or_else(|| "—".into(), |pct| format!("{pct:.1}%"))
}

pub fn run() -> eframe::Result {
    let opts = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_inner_size([1180., 765.])
            .with_min_inner_size([930., 590.]),
        ..Default::default()
    };
    eframe::run_native(
        "Kanshi  ·  HyMeKo",
        opts,
        Box::new(|cc| {
            let ctx = cc.egui_ctx.clone();
            ctx.set_visuals(Visuals::dark());
            ctx.global_style_mut(|s| {
                s.visuals.panel_fill = BG;
                s.visuals.window_fill = PANEL;
                s.visuals.override_text_color = Some(TEXT);
                s.visuals.selection.bg_fill = Color32::from_rgb(24, 82, 111);
                s.visuals.widgets.hovered.bg_stroke = Stroke::new(1., CYAN);
                s.animation_time = 0.1;
            });
            Ok(Box::new(App::new(ctx)))
        }),
    )
}

impl App {
    fn new(ctx: Context) -> Self {
        let period = Duration::from_secs(1);
        App {
            feed: Feed::start(ctx, period),
            snapshot: None,
            history: VecDeque::new(),
            error: None,
            period,
            frozen: false,
            page: match std::env::args().nth(1).as_deref() {
                Some("--cores" | "--gpu") => Page::Units,
                Some("--info") => Page::Info,
                Some("--system") => Page::System,
                _ => Page::List,
            },
            english: std::env::args().any(|a| a == "--en"),
            search: String::new(),
            grouped: false,
            sort: Column::Cpu,
            descending: true,
            collapsed: HashSet::new(),
            selected: None,
            confirm: None,
            notice: None,
            analysis: None,
            pending: None,
            rule: patterns::BUSY.into(),
            units: units::Units::new(),
            info: info::Info::default(),
            config: config::Panel::default(),
        }
    }
    fn tr<'a>(&self, hu: &'a str, en: &'a str) -> &'a str {
        if self.english { en } else { hu }
    }
    fn update(&mut self, ctx: &Context) {
        if let Some(update) = self.feed.poll()
            && !self.frozen
        {
            match update {
                Ok(data) => {
                    self.error = None;
                    if let Some(cpu) = data.cpu {
                        self.history.push_back(History {
                            cpu,
                            ram: data.memory_pct(),
                            io: data.io,
                            processes: data.index.len(),
                            cores: data.loads.clone(),
                            at: data.raw.at,
                        });
                        while self.history.front().is_some_and(|s| {
                            data.raw.at.duration_since(s.at) > Duration::from_secs(60)
                        }) {
                            self.history.pop_front();
                        }
                    }
                    self.collapsed.retain(|id| data.find(*id).is_some());
                    if self
                        .selected
                        .as_ref()
                        .is_some_and(|d| data.find(d.id).is_none())
                    {
                        self.selected = None;
                        self.confirm = None;
                        self.notify(
                            self.tr("A folyamat kilépett", "Process exited").into(),
                            AMBER,
                        );
                    }
                    self.snapshot = Some(data);
                }
                Err(e) => self.error = Some(e),
            }
        }
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(analysis) => {
                    self.analysis = Some(analysis);
                    self.pending = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.pending = None;
                    self.notify("HyMeKo error".into(), RED);
                }
                _ => {}
            }
        }
        if self
            .notice
            .as_ref()
            .is_some_and(|(_, _, at)| at.elapsed() > Duration::from_secs(5))
        {
            self.notice = None;
        }
        ctx.request_repaint_after(Duration::from_secs(2));
    }

    fn notify(&mut self, msg: String, color: Color32) {
        self.notice = Some((msg, color, std::time::Instant::now()));
    }
    fn pause(&mut self) {
        self.frozen = !self.frozen;
        if !self.frozen {
            self.feed.refresh(self.period);
        }
    }

    fn header(&mut self, ui: &mut Ui, r: Rect) {
        let w = r.width();
        let logo = rect(r, 0., 6., 32., 32.);
        ui.painter().rect_filled(logo, 7, CYAN);
        let points = [
            (5., 17.),
            (10., 17.),
            (14., 8.),
            (18., 24.),
            (22., 14.),
            (27., 14.),
        ];
        ui.painter().add(Shape::line(
            points.map(|(x, y)| point(logo, x, y)).to_vec(),
            Stroke::new(2., BG),
        ));
        let mut x = if w < 992. {
            42.
        } else {
            text(ui, point(r, 43., 21.), "KANSHI", 20., TEXT);
            158.
        };
        let wide = [
            (Page::List, self.tr("Folyamatok", "Processes"), 106.),
            (Page::Tree, self.tr("Folyamatfa", "Process tree"), 110.),
            (Page::Load, self.tr("Teljesítmény", "Performance"), 115.),
            (Page::Pattern, "HyMeKo", 94.),
            (Page::Units, self.tr("Magok", "Units"), 83.),
            (Page::Info, self.tr("Adatlap", "App info"), 79.),
            (Page::System, self.tr("Rendszer", "System"), 86.),
        ];
        let compact = [
            (Page::List, self.tr("Lista", "List"), 57.),
            (Page::Tree, self.tr("Fa", "Tree"), 48.),
            (Page::Load, self.tr("Grafikon", "Charts"), 82.),
            (Page::Pattern, "HyMeKo", 82.),
            (Page::Units, self.tr("Magok", "Units"), 70.),
            (Page::Info, self.tr("Adatlap", "App info"), 77.),
            (Page::System, self.tr("Rendszer", "System"), 78.),
        ];
        for (page, name, width) in if w < 1140. { compact } else { wide } {
            if key(ui, rect(r, x, 5., width, 34.), name, self.page == page) {
                self.page = page;
            }
            x += width + 5.;
        }
        if key(
            ui,
            rect(r, w - 267., 5., 90., 34.),
            &format!("{} ms", self.period.as_millis()),
            false,
        ) {
            self.period = Duration::from_millis(match self.period.as_millis() {
                1000 => 500,
                500 => 250,
                250 => 2000,
                _ => 1000,
            });
            self.feed.refresh(self.period);
        }
        if key(
            ui,
            rect(r, w - 171., 5., 106., 34.),
            if self.frozen {
                self.tr("Folytatás", "Resume")
            } else {
                self.tr("Szünet", "Pause")
            },
            self.frozen,
        ) {
            self.pause();
        }
        if key(
            ui,
            rect(r, w - 59., 5., 59., 34.),
            self.tr("EN", "HU"),
            false,
        ) {
            self.english = !self.english;
        }
    }

    fn pattern_page(&mut self, ui: &mut Ui, r: Rect, data: &Arc<Snapshot>) {
        let w = r.width();
        let x = w * 0.47;
        let pending = self.pending.is_some();
        text(
            ui,
            point(r, 2., 19.),
            self.tr("HyMeKo   /   Pillanatkép", "HyMeKo   /   Snapshot"),
            18.,
            TEXT,
        );
        if key(
            ui,
            rect(r, w - 440., 1., 134., 34.),
            self.tr("CPU > ¼ mag", "CPU > ¼ core"),
            self.rule == patterns::BUSY,
        ) {
            self.rule = patterns::BUSY.into();
        }
        if key(
            ui,
            rect(r, w - 300., 1., 140., 34.),
            self.tr("Szülő és gyerek", "Parent and child"),
            self.rule == patterns::CHILDREN,
        ) {
            self.rule = patterns::CHILDREN.into();
        }
        if key(
            ui,
            rect(r, w - 154., 1., 154., 34.),
            if pending {
                "…"
            } else {
                self.tr("Lekérdezés", "Run query")
            },
            true,
        ) && !pending
        {
            let (send, recv) = mpsc::channel();
            let raw = data.clone();
            let rule = self.rule.clone();
            let ctx = ui.ctx().clone();
            self.pending = Some(recv);
            std::thread::spawn(move || {
                let _ = send.send(patterns::analyze(&raw, &rule));
                ctx.request_repaint();
            });
        }
        let body = rect(r, 0., 56., x - 14., r.height() - 120.);
        ui.painter().rect_filled(body, 5, PANEL);
        ui.scope_builder(UiBuilder::new().max_rect(body.shrink(12.)), |ui| {
            ScrollArea::both().id_salt("rule").show(ui, |ui| {
                ui.add(
                    TextEdit::multiline(&mut self.rule)
                        .code_editor()
                        .desired_rows(12)
                        .desired_width(body.width() - 30.),
                );
            });
        });
        text(
            ui,
            point(r, 0., r.height() - 39.),
            self.tr(
                "A szülő nélküli folyamatokhoz nincs él.",
                "Edges require an observed parent.",
            ),
            14.,
            GREY,
        );
        let result = rect(r, x, 56., w - x, r.height() - 120.);
        ui.painter().rect_filled(result, 5, PANEL);
        ui.scope_builder(UiBuilder::new().max_rect(result.shrink(12.)), |ui| {
            ScrollArea::both().id_salt("results").show(ui, |ui| {
                ui.monospace(if pending {
                    "…"
                } else if let Some(a) = &self.analysis {
                    &a.result
                } else {
                    self.tr(
                        "Futtass egy mintát az aktuális adatokon.",
                        "Run a pattern against the current sample.",
                    )
                });
            });
        });
        if let Some(a) = &self.analysis {
            if key(
                ui,
                rect(r, x, r.height() - 52., 191., 36.),
                self.tr("Gráf másolása", "Copy graph"),
                false,
            ) {
                ui.ctx().copy_text(a.source.clone());
            }
            if key(
                ui,
                rect(r, x + 201., r.height() - 52., 190., 36.),
                self.tr("Eredmény másolása", "Copy results"),
                false,
            ) {
                ui.ctx().copy_text(a.result.clone());
            }
        }
    }

    fn confirmation(&mut self, ctx: &Context) {
        let Some(prompt) = &self.confirm else { return };
        let force = prompt.force;
        let mut submit = false;
        let response = egui::Modal::new(egui::Id::new("terminate")).show(ctx, |ui| {
            ui.set_width(405.);
            ui.heading(self.tr("Megerősítés", "Confirm action"));
            ui.add_space(10.);
            ui.monospace(format!("{}    PID {}", prompt.name, prompt.id.pid));
            ui.add_space(10.);
            ui.label(if force {
                self.tr(
                    "A kényszerített leállításkor a nem mentett adatok elveszhetnek.",
                    "Forcing this process to exit can discard unsaved data.",
                )
            } else {
                self.tr(
                    "Küldjünk bezárási kérést az alkalmazás ablakainak?",
                    "Ask this application's windows to close?",
                )
            });
            ui.add_space(15.);
            ui.horizontal(|ui| {
                if ui.button(self.tr("Mégse", "Cancel")).clicked() {
                    ui.close();
                }
                let label = if force {
                    self.tr("Kényszerített leállítás", "Force end task")
                } else {
                    self.tr("Bezárás kérése", "Request close")
                };
                if ui
                    .button(RichText::new(label).color(if force { RED } else { CYAN }))
                    .clicked()
                {
                    submit = true;
                }
            });
        });
        if submit {
            let id = prompt.id;
            self.confirm = None;
            if !self.frozen
                && self.error.is_none()
                && self
                    .snapshot
                    .as_ref()
                    .is_some_and(|s| s.find(id).is_some() && s.raw.at.elapsed() <= self.period * 3)
            {
                match platform::end(id, force) {
                    Ok(()) => self.notify(self.tr("Kérés elküldve", "Request sent").into(), MINT),
                    Err(e) => self.notify(e.to_string(), RED),
                }
                self.feed.refresh(self.period);
            }
        } else if response.should_close() {
            self.confirm = None;
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        self.draw(ui)
    }
}
impl App {
    fn draw(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.update(&ctx);
        if self.confirm.is_none() {
            if ctx.input(|i| i.key_pressed(Key::F5)) {
                self.frozen = false;
                self.feed.refresh(self.period);
            }
            if ctx.input(|i| i.key_pressed(Key::Escape)) {
                self.selected = None;
                self.search.clear();
            }
            if !ctx.egui_wants_keyboard_input() && ctx.input(|i| i.key_pressed(Key::Space)) {
                self.pause();
            }
        }
        let all = ui.max_rect();
        ui.painter().rect_filled(all, 0, BG);
        let r = all.shrink(18.);
        self.header(ui, r);
        let Some(data) = self.snapshot.clone() else {
            text(
                ui,
                r.center() - vec2(150., 0.),
                self.error.as_deref().unwrap_or("…"),
                16.,
                GREY,
            );
            return;
        };
        let w = r.width();
        self.metrics(ui, rect(r, 0., 59., w, 106.), &data);
        let body = rect(r, 0., 183., w, r.height() - 218.);
        if self.page != Page::Units {
            self.units.stop();
        }
        match self.page {
            Page::List | Page::Tree => self.process_table(ui, body, &data),
            Page::Load => self.performance(ui, body, &data),
            Page::Pattern => self.pattern_page(ui, body, &data),
            Page::Units => self.units.draw(ui, body, &data, self.english, self.frozen),
            Page::Info => self.info_page(ui, body, &data),
            Page::System => self.config.draw(ui, body, &data, self.english),
        }
        let y = r.height() - 8.;
        ui.painter()
            .hline(r.x_range(), r.bottom() - 27., Stroke::new(1., EDGE));
        let stale = data.raw.at.elapsed() > self.period * 3;
        let (msg, color) = if let Some(e) = &self.error {
            (e.clone(), RED)
        } else if self.frozen {
            (
                self.tr(
                    "SZÜNET   /   rögzített nézet",
                    "PAUSED   /   frozen display",
                )
                .into(),
                AMBER,
            )
        } else if stale {
            (self.tr("ELAVULT MINTA", "STALE SAMPLE").into(), RED)
        } else if let Some((msg, color, _)) = &self.notice {
            (msg.clone(), *color)
        } else {
            (
                format!(
                    "{}    /    {} ms    /    {} {}",
                    self.tr("ÉLŐ", "LIVE"),
                    data.interval.as_millis(),
                    data.raw.cores.len(),
                    self.tr("logikai processzor", "logical processors")
                ),
                MINT,
            )
        };
        ui.painter().circle_filled(point(r, 5., y), 3.7, color);
        text(ui, point(r, 17., y), msg, 13., color);
        mono(
            ui,
            point(r, w, y),
            self.tr(
                "Ctrl+F  keresés    F5  frissítés    Esc  vissza",
                "Ctrl+F  search    F5  refresh    Esc  back",
            ),
            12.,
            GREY,
            Align2::RIGHT_CENTER,
        );
        self.confirmation(&ctx);
    }
}
