use eframe::egui::*;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::time::{Duration, Instant};
use szimat::disk::{self, Drive};
use szimat::tree::{Id, Kind, Progress, Tree};

mod files;
mod map;

const BG: Color32 = Color32::from_rgb(12, 21, 30);
const TILE: Color32 = Color32::from_rgb(21, 34, 47);
const RULE: Color32 = Color32::from_rgb(42, 61, 75);
const TEXT: Color32 = Color32::from_rgb(233, 241, 247);
const DIM: Color32 = Color32::from_rgb(151, 173, 191);
const GOLD: Color32 = Color32::from_rgb(255, 176, 87);
const MINT: Color32 = Color32::from_rgb(97, 219, 192);
const WARN: Color32 = Color32::from_rgb(253, 130, 101);

fn at(r: Rect, x: f32, y: f32) -> Pos2 {
    r.min + vec2(x, y)
}
fn box_at(r: Rect, x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(at(r, x, y), vec2(w, h))
}
fn label(ui: &Ui, pos: Pos2, s: impl ToString, px: f32, ink: Color32) {
    ui.painter().text(
        pos,
        Align2::LEFT_CENTER,
        s.to_string(),
        FontId::proportional(px),
        ink,
    );
}
fn value(ui: &Ui, pos: Pos2, s: impl ToString, px: f32, ink: Color32) {
    ui.painter().text(
        pos,
        Align2::RIGHT_CENTER,
        s.to_string(),
        FontId::monospace(px),
        ink,
    );
}
fn clipped(ui: &Ui, r: Rect, s: impl ToString, px: f32, ink: Color32) {
    ui.painter()
        .with_clip_rect(r.intersect(ui.clip_rect()))
        .text(
            r.left_center(),
            Align2::LEFT_CENTER,
            s.to_string(),
            FontId::proportional(px),
            ink,
        );
}
fn button(ui: &mut Ui, r: Rect, text: &str, active: bool) -> bool {
    ui.put(
        r,
        Button::new(
            RichText::new(text)
                .size(14.)
                .color(if active { MINT } else { TEXT }),
        )
        .fill(if active {
            Color32::from_rgb(19, 62, 62)
        } else {
            TILE
        })
        .stroke(Stroke::new(1., if active { MINT } else { RULE }))
        .corner_radius(6),
    )
    .clicked()
}
fn bytes(n: u64) -> String {
    let mut x = n as f64;
    let mut unit = "B";
    for next in ["KiB", "MiB", "GiB", "TiB", "PiB"] {
        if x < 1024. {
            break;
        }
        x /= 1024.;
        unit = next;
    }
    if unit == "B" {
        format!("{n} B")
    } else {
        format!("{x:.2} {unit}")
    }
}
fn share(size: u64, all: u64) -> f32 {
    (size as f64 / all.max(1) as f64).min(1.) as f32
}

enum Update {
    Progress(Progress),
    Complete(std::io::Result<Tree>),
}
struct Scan {
    root: PathBuf,
    since: Instant,
    cancel: Arc<AtomicBool>,
    messages: mpsc::Receiver<Update>,
    progress: Progress,
}
impl Drop for Scan {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Tree,
    Files,
    Search,
    Skips,
}

struct Browser {
    tree: Arc<Tree>,
    root: Id,
    picked: Id,
    opened: HashSet<Id>,
    rows: Vec<(Id, usize)>,
    map: map::FolderMap,
    logical: bool,
    page: Page,
    query: String,
    pending: Option<mpsc::Receiver<Vec<Id>>>,
    reset_scroll: bool,
    hovered: Option<Id>,
    history: Vec<Id>,
}
impl Browser {
    fn new(tree: Tree, ctx: &Context) -> Self {
        let mut b = Self {
            tree: Arc::new(tree),
            root: 0,
            picked: 0,
            opened: HashSet::new(),
            rows: vec![],
            map: map::FolderMap::default(),
            logical: false,
            page: Page::Tree,
            query: String::new(),
            pending: None,
            reset_scroll: true,
            hovered: None,
            history: vec![],
        };
        b.rebuild(ctx, true);
        b
    }
    fn enter(&mut self, ctx: &Context, id: Id, remember: bool) {
        if !self.tree.nodes[id].folder() {
            return;
        }
        if remember && self.root != id {
            self.history.push(self.root);
        }
        self.root = id;
        self.picked = id;
        self.page = Page::Tree;
        self.query.clear();
        self.opened.clear();
        self.rebuild(ctx, true);
    }
    fn rebuild(&mut self, ctx: &Context, reset: bool) {
        self.pending = None;
        self.reset_scroll = reset;
        self.rows.clear();
        if self.page == Page::Tree {
            let mut work: Vec<_> = self
                .tree
                .sorted(self.root, self.logical)
                .into_iter()
                .rev()
                .map(|id| (id, 0))
                .collect();
            while let Some((id, level)) = work.pop() {
                self.rows.push((id, level));
                if self.opened.contains(&id) {
                    work.extend(
                        self.tree
                            .sorted(id, self.logical)
                            .into_iter()
                            .rev()
                            .map(|child| (child, level + 1)),
                    );
                }
            }
        } else {
            let (send, recv) = mpsc::channel();
            let tree = self.tree.clone();
            let ctx = ctx.clone();
            let (root, logical, skips) = (self.root, self.logical, self.page == Page::Skips);
            let query = if self.page == Page::Search {
                self.query.clone()
            } else {
                String::new()
            };
            self.pending = Some(recv);
            std::thread::spawn(move || {
                let _ = send.send(tree.largest(root, &query, logical, skips));
                ctx.request_repaint();
            });
        }
    }
}

struct Szimat {
    dog: TextureHandle,
    drives: Vec<Drive>,
    browser: Option<Browser>,
    scan: Option<Scan>,
    notice: Option<String>,
    queued: Option<PathBuf>,
}

pub fn run() -> eframe::Result {
    let icon = IconData {
        rgba: include_bytes!(concat!(env!("OUT_DIR"), "/icon.rgba")).to_vec(),
        width: 256,
        height: 256,
    };
    let opts = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_icon(icon)
            .with_inner_size([1230., 808.])
            .with_min_inner_size([980., 625.])
            .with_drag_and_drop(true),
        ..Default::default()
    };
    eframe::run_native(
        "Szimat  ·  HyMeKo",
        opts,
        Box::new(|cc| {
            let ctx = &cc.egui_ctx;
            ctx.set_visuals(Visuals::dark());
            ctx.global_style_mut(|s| {
                s.visuals.override_text_color = Some(TEXT);
                s.visuals.panel_fill = BG;
                s.visuals.widgets.hovered.bg_stroke = Stroke::new(1., MINT);
                s.animation_time = 0.1;
            });
            let image = ColorImage::from_rgba_premultiplied(
                [768, 313],
                include_bytes!(concat!(env!("OUT_DIR"), "/szimat.rgba")),
            );
            let dog = ctx.load_texture("Szimat", image, TextureOptions::LINEAR);
            Ok(Box::new(Szimat {
                dog,
                drives: disk::drives(),
                browser: None,
                scan: None,
                notice: None,
                queued: std::env::args_os().nth(1).map(PathBuf::from),
            }))
        }),
    )
}

impl Szimat {
    fn mascot(&self, ui: &Ui, r: Rect) {
        let r = Rect::from_center_size(
            r.center(),
            vec2(r.width(), r.width() / self.dog.aspect_ratio()),
        );
        ui.painter().image(
            self.dog.id(),
            r,
            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
            Color32::WHITE,
        );
    }

    fn start(&mut self, root: PathBuf, ctx: &Context) {
        if let Some(active) = &self.scan {
            active.cancel.store(true, Ordering::Relaxed);
            self.queued = Some(root);
            return;
        }
        self.notice = None;
        let cancel = Arc::new(AtomicBool::new(false));
        let (send, messages) = mpsc::channel();
        self.scan = Some(Scan {
            root: root.clone(),
            since: Instant::now(),
            cancel: cancel.clone(),
            messages,
            progress: Progress::default(),
        });
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = Tree::scan(&root, &cancel, |update| {
                let _ = send.send(Update::Progress(update));
                ctx.request_repaint();
            });
            let _ = send.send(Update::Complete(result));
            ctx.request_repaint();
        });
    }

    fn poll(&mut self, ctx: &Context) {
        if let Some(scan) = &mut self.scan {
            loop {
                match scan.messages.try_recv() {
                    Ok(Update::Progress(p)) => scan.progress = p,
                    Ok(Update::Complete(result)) => {
                        if !scan.cancel.load(Ordering::Relaxed) {
                            match result {
                                Ok(tree) => {
                                    self.browser = Some(Browser::new(tree, ctx));
                                    self.drives = disk::drives();
                                }
                                Err(e) => self.notice = Some(format!("Nem olvasható a mappa: {e}")),
                            }
                        } else {
                            self.notice = Some("A vizsgálat leállt.".into());
                        }
                        self.scan = None;
                        break;
                    }
                    Err(mpsc::TryRecvError::Disconnected) => {
                        self.scan = None;
                        self.notice = Some("A bejárás megszakadt.".into());
                        break;
                    }
                    Err(mpsc::TryRecvError::Empty) => break,
                }
            }
        }
        if self.scan.is_none()
            && let Some(root) = self.queued.take()
        {
            self.start(root, ctx);
        }
    }

    fn scan_progress(&self, ui: &Ui, r: Rect, s: &Scan) {
        let middle = r.center();
        self.mascot(
            ui,
            Rect::from_center_size(middle - vec2(0., 111.), vec2(368., 150.)),
        );
        let title = if s.cancel.load(Ordering::Relaxed) {
            "Leállítás…"
        } else {
            "Könyvtárak bejárása…"
        };
        ui.painter().text(
            middle,
            Align2::CENTER_CENTER,
            title,
            FontId::proportional(27.),
            GOLD,
        );
        ui.painter().text(
            middle + vec2(0., 46.),
            Align2::CENTER_CENTER,
            format!(
                "{}     /     {} fájl     /     {} mappa     /     {:.1} s",
                bytes(s.progress.bytes),
                s.progress.files,
                s.progress.folders,
                s.since.elapsed().as_secs_f32()
            ),
            FontId::monospace(15.),
            TEXT,
        );
        let line = Rect::from_center_size(middle + vec2(0., 91.), vec2(r.width() - 80., 28.));
        ui.painter().with_clip_rect(line).text(
            line.center(),
            Align2::CENTER_CENTER,
            s.progress.path.display().to_string(),
            FontId::proportional(14.),
            DIM,
        );
        ui.ctx().request_repaint_after(Duration::from_millis(300));
    }

    fn welcome(&mut self, ui: &mut Ui, r: Rect) {
        let center = r.center();
        self.mascot(
            ui,
            Rect::from_center_size(center - vec2(0., 121.), vec2(375., 153.)),
        );
        ui.painter().text(
            center - vec2(0., 16.),
            Align2::CENTER_CENTER,
            "Hol fogyott el a hely?",
            FontId::proportional(27.),
            TEXT,
        );
        let width = (r.width() - 60.).min(830.);
        let zone = Rect::from_center_size(center + vec2(0., 128.), vec2(width, 190.));
        let mut request = None;
        ui.scope_builder(UiBuilder::new().max_rect(zone), |ui| {
            ScrollArea::vertical().show(ui, |ui| {
                for drive in &self.drives {
                    let (bar, click) = ui
                        .allocate_exact_size(vec2(ui.available_width() - 12., 79.), Sense::click());
                    if click.clicked() {
                        request = Some(drive.root.clone());
                    }
                    ui.painter()
                        .rect_filled(bar, 7, if click.hovered() { RULE } else { TILE });
                    label(ui, at(bar, 17., 26.), drive.root.display(), 19., TEXT);
                    value(
                        ui,
                        at(bar, bar.width() - 17., 26.),
                        format!("{} szabad / {}", bytes(drive.free), bytes(drive.total)),
                        15.,
                        DIM,
                    );
                    let usage = 1. - share(drive.free, drive.total);
                    let line = box_at(bar, 17., 54., bar.width() - 34., 8.);
                    ui.painter().rect_filled(line, 3, BG);
                    ui.painter().rect_filled(
                        Rect::from_min_size(line.min, vec2(line.width() * usage, 8.)),
                        3,
                        if usage > 0.9 { WARN } else { MINT },
                    );
                }
            });
        });
        if let Some(path) = request {
            self.start(path, ui.ctx());
        }
    }
}

impl eframe::App for Szimat {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll(&ctx);
        let all = ui.max_rect();
        let r = all.shrink(18.);
        let w = r.width();
        ui.painter().rect_filled(all, 0, BG);
        self.mascot(ui, box_at(r, 0., 0., 111., 57.6));
        label(ui, at(r, 119., 18.), "SZIMAT", 23., TEXT);
        label(
            ui,
            at(r, 120., 43.),
            "HyMeKo   /   Lemezhasználat",
            13.,
            DIM,
        );
        let mut request = None;
        let visible = (((w - 710.) / 69.) as usize).min(self.drives.len());
        let mut x = w - 373. - visible as f32 * 69.;
        let root = self
            .scan
            .as_ref()
            .map(|s| &s.root)
            .or_else(|| self.browser.as_ref().map(|b| &b.tree.root));
        for d in self.drives.iter().take(visible) {
            if button(
                ui,
                box_at(r, x, 8., 61., 39.),
                &d.root.display().to_string(),
                root == Some(&d.root),
            ) {
                request = Some(d.root.clone())
            }
            x += 69.;
        }
        if button(
            ui,
            box_at(r, w - 372., 8., 158., 39.),
            "Mappa választása…",
            false,
        ) && let Some(folder) = rfd::FileDialog::new()
            .set_title("Mappa választása")
            .pick_folder()
        {
            request = Some(folder);
        }
        if let Some(scan) = &self.scan {
            if button(
                ui,
                box_at(r, w - 205., 8., 205., 39.),
                "Vizsgálat leállítása",
                false,
            ) || ctx.input(|i| i.key_pressed(Key::Escape))
            {
                scan.cancel.store(true, Ordering::Relaxed);
                self.queued = None;
            }
        } else if let Some(b) = &self.browser {
            if button(
                ui,
                box_at(r, w - 205., 8., 205., 39.),
                "Újramérés     F5",
                false,
            ) || ctx.input(|i| i.key_pressed(Key::F5))
            {
                request = Some(b.tree.root.clone());
            }
        } else if button(
            ui,
            box_at(r, w - 205., 8., 205., 39.),
            "Meghajtók frissítése",
            false,
        ) {
            self.drives = disk::drives();
        }
        if let Some(path) =
            ctx.input(|i| i.raw.dropped_files.first().map(|f| f.path().to_path_buf()))
        {
            request = if path.is_dir() {
                Some(path)
            } else {
                path.parent().map(PathBuf::from)
            };
        }
        if let Some(path) = request {
            self.start(path, &ctx);
        }
        ui.painter()
            .hline(r.x_range(), r.top() + 70., Stroke::new(1., RULE));
        let area = box_at(r, 0., 84., w, r.height() - 117.);
        if let Some(scan) = &self.scan {
            self.scan_progress(ui, area, scan);
        } else if let Some(b) = &mut self.browser {
            b.draw(ui, area, &mut self.notice);
        } else {
            self.welcome(ui, area);
        }
        let footer = box_at(r, 0., r.height() - 21., w - 176., 20.);
        let description = if let Some(b) = &self.browser {
            format!(
                "{} fájlútvonal   ·   {} mappa   ·   {} további hivatkozás   ·   {} becslés   ·   {:.1} s",
                b.tree.nodes[0].files,
                b.tree.folders,
                b.tree.duplicates,
                b.tree.estimates,
                b.tree.duration.as_secs_f32()
            )
        } else {
            "Válassz meghajtót vagy húzz ide egy mappát.".into()
        };
        clipped(
            ui,
            footer,
            self.notice.as_ref().unwrap_or(&description),
            13.,
            if self.notice.is_some() { WARN } else { DIM },
        );
        value(
            ui,
            r.right_bottom() - vec2(0., 11.),
            "CSAK OLVASÁS",
            12.,
            MINT,
        );
    }
}
