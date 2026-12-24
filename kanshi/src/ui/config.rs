//! Collect static inventory on demand. No serial numbers or host identifiers.
use super::*;
use windows_sys::Win32::{
    Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives},
    System::{Registry::*, SystemInformation::*, WindowsProgramming::DRIVE_FIXED},
};

fn reg(key: &str, field: &str) -> String {
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<_>>();
    let mut buffer = [0u16; 512];
    let mut len = size_of_val(&buffer) as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            wide(key).as_ptr(),
            wide(field).as_ptr(),
            RRF_RT_REG_SZ | RRF_SUBKEY_WOW6464KEY,
            std::ptr::null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut len,
        )
    };
    if status != 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buffer[..len as usize / 2])
        .trim_matches('\0')
        .trim()
        .to_owned()
}

fn physical_cores() -> Option<usize> {
    let mut size = 0;
    unsafe {
        GetLogicalProcessorInformation(std::ptr::null_mut(), &mut size);
    }
    let stride = size_of::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION>();
    if size == 0 || size > 1024 * 1024 || !(size as usize).is_multiple_of(stride) {
        return None;
    }
    let mut info = vec![SYSTEM_LOGICAL_PROCESSOR_INFORMATION::default(); size as usize / stride];
    if unsafe { GetLogicalProcessorInformation(info.as_mut_ptr(), &mut size) } == 0 {
        return None;
    }
    let count = info
        .iter()
        .take(size as usize / stride)
        .filter(|v| v.Relationship == RelationProcessorCore)
        .count();
    (count > 0).then_some(count)
}

struct Inventory {
    cpu: String,
    cores: Option<usize>,
    model: String,
    board: String,
    bios: String,
    os: String,
    ram: Option<u64>,
    gpus: Vec<(String, u64)>,
    volumes: Vec<(char, u64, u64)>,
}

impl Inventory {
    fn read() -> Self {
        let board = |f| reg(r"HARDWARE\DESCRIPTION\System\BIOS", f);
        let win = |f| reg(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion", f);
        let build = win("CurrentBuildNumber");
        let mut os = win("ProductName");
        if build.parse::<u32>().is_ok_and(|v| v >= 22000) && os.starts_with("Windows 10 ") {
            os = os.replacen("Windows 10 ", "Windows 11 ", 1);
        }
        let join = |fields: &[String]| {
            fields
                .iter()
                .filter(|s| !s.is_empty())
                .map(String::as_str)
                .collect::<Vec<_>>()
                .join("  ·  ")
        };
        let mut kb = 0;
        let ram = (unsafe { GetPhysicallyInstalledSystemMemory(&mut kb) } != 0)
            .then_some(kb.saturating_mul(1024));
        let mask = unsafe { GetLogicalDrives() };
        let mut volumes = Vec::new();
        for index in 0..26 {
            if mask & (1 << index) == 0 {
                continue;
            }
            let letter = (b'A' + index) as char;
            let root = [letter as u16, 58, 92, 0];
            if unsafe { GetDriveTypeW(root.as_ptr()) } != DRIVE_FIXED {
                continue;
            }
            let (mut capacity, mut free) = (0, 0);
            if unsafe {
                GetDiskFreeSpaceExW(
                    root.as_ptr(),
                    std::ptr::null_mut(),
                    &mut capacity,
                    &mut free,
                )
            } != 0
                && capacity > 0
            {
                volumes.push((letter, capacity, free.min(capacity)));
            }
        }
        Inventory {
            cpu: reg(
                r"HARDWARE\DESCRIPTION\System\CentralProcessor\0",
                "ProcessorNameString",
            ),
            cores: physical_cores(),
            model: join(&[board("SystemManufacturer"), board("SystemProductName")]),
            board: join(&[board("BaseBoardManufacturer"), board("BaseBoardProduct")]),
            bios: join(&[board("BIOSVersion"), board("BIOSReleaseDate")]),
            os: join(&[
                os,
                win("DisplayVersion"),
                build,
                std::env::consts::ARCH.into(),
            ]),
            ram,
            gpus: crate::gpu::adapters().into_values().collect(),
            volumes,
        }
    }
}

#[derive(Default)]
pub(super) struct Panel {
    data: Option<Inventory>,
    pending: Option<mpsc::Receiver<Inventory>>,
}

fn gib(n: u64) -> String {
    format!("{:.1} GiB", n as f64 / 1073741824.)
}

fn block(ui: &mut Ui, title: &str, fields: Vec<(&str, String)>, accent: Color32) {
    egui::Frame::new()
        .fill(PANEL)
        .inner_margin(16)
        .corner_radius(6)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(title).monospace().size(14.).color(accent));
            ui.add_space(8.);
            for (key, value) in fields {
                ui.horizontal_top(|ui| {
                    ui.add_sized(
                        [115., 19.],
                        Label::new(RichText::new(key).color(GREY)).halign(Align::Min),
                    );
                    ui.add(
                        Label::new(
                            RichText::new(if value.is_empty() {
                                "—".to_string()
                            } else {
                                value
                            })
                            .size(14.)
                            .color(TEXT),
                        )
                        .wrap(),
                    );
                });
            }
        });
}

impl Panel {
    pub(super) fn draw(&mut self, ui: &mut Ui, r: Rect, snapshot: &Snapshot, en: bool) {
        let t = |hu, eng| if en { eng } else { hu };
        if let Some(rx) = &self.pending
            && let Ok(value) = rx.try_recv()
        {
            self.data = Some(value);
            self.pending = None;
        }
        let refresh = key(
            ui,
            rect(r, r.width() - 147., 0., 147., 34.),
            t("Újraolvasás", "Refresh"),
            false,
        );
        if (self.data.is_none() || refresh) && self.pending.is_none() {
            let ctx = ui.ctx().clone();
            let (send, recv) = mpsc::channel();
            self.pending = Some(recv);
            std::thread::spawn(move || {
                let _ = send.send(Inventory::read());
                ctx.request_repaint();
            });
        }
        text(
            ui,
            point(r, 0., 17.),
            if self.pending.is_some() {
                t("Rendszeradatok betöltése…", "Reading system…")
            } else {
                t("Rendszerkonfiguráció", "System configuration")
            },
            18.,
            TEXT,
        );
        let Some(info) = &self.data else { return };
        let area = rect(r, 0., 46., r.width(), r.height() - 54.);
        let minutes = unsafe { GetTickCount64() } / 60000;
        ui.scope_builder(UiBuilder::new().max_rect(area), |ui| {
            ScrollArea::vertical().id_salt("inventory").show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(12., 9.);
                ui.columns(2, |columns| {
                    block(
                        &mut columns[0],
                        t("RENDSZER", "SYSTEM"),
                        vec![
                            (t("Gép", "Machine"), info.model.clone()),
                            ("Windows", info.os.clone()),
                            (t("Alaplap", "Mainboard"), info.board.clone()),
                            ("BIOS", info.bios.clone()),
                            (
                                t("Üzemidő", "Uptime"),
                                format!(
                                    "{} {}  {:02} h  {:02} min",
                                    minutes / 1440,
                                    t("nap", "days"),
                                    minutes / 60 % 24,
                                    minutes % 60
                                ),
                            ),
                        ],
                        CYAN,
                    );
                    block(
                        &mut columns[0],
                        t("PROCESSZOR ÉS MEMÓRIA", "PROCESSOR AND MEMORY"),
                        vec![
                            ("CPU", info.cpu.clone()),
                            (
                                t("Fizikai magok", "Physical cores"),
                                info.cores.map(|c| c.to_string()).unwrap_or_default(),
                            ),
                            (
                                t("Logikai CPU", "Logical CPUs"),
                                snapshot.raw.cores.len().to_string(),
                            ),
                            (
                                t("Telepített RAM", "Installed RAM"),
                                info.ram.map(gib).unwrap_or_default(),
                            ),
                            (t("Használható", "Usable RAM"), gib(snapshot.raw.physical)),
                        ],
                        MINT,
                    );
                    let mut video = vec![];
                    for (name, bytes) in &info.gpus {
                        video.push((t("Videokártya", "Adapter"), name.clone()));
                        video.push((t("Dedikált VRAM", "Dedicated"), gib(*bytes)));
                    }
                    if video.is_empty() {
                        video.push(("GPU", "—".into()));
                    }
                    block(&mut columns[1], t("GRAFIKA", "GRAPHICS"), video, LILAC);
                    egui::Frame::new()
                        .fill(PANEL)
                        .inner_margin(16)
                        .corner_radius(6)
                        .show(&mut columns[1], |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(
                                RichText::new(t("HELYI KÖTETEK", "LOCAL VOLUMES"))
                                    .monospace()
                                    .size(14.)
                                    .color(AMBER),
                            );
                            for &(letter, total, free) in &info.volumes {
                                ui.label(format!(
                                    "{letter}:    {} / {}   {}",
                                    gib(free),
                                    gib(total),
                                    t("szabad", "free")
                                ));
                                ui.add(
                                    ProgressBar::new(1. - free as f32 / total as f32)
                                        .fill(CYAN)
                                        .desired_height(7.),
                                );
                            }
                        });
                });
            });
        });
    }
}
#[test]
fn real_inventory_has_processor_memory_and_windows() {
    let info = Inventory::read();
    assert!(!info.cpu.is_empty() && info.os.contains("Windows"));
    assert!(info.ram.is_some_and(|ram| ram > 0));
    assert!(info.cores.is_some());
    assert!(info.volumes.iter().any(|(_, t, f)| t >= f && *t > 0));
    println!(
        "CPU cores {:?}, installed RAM {:?}, {} display adapters, {} volumes",
        info.cores,
        info.ram.map(gib),
        info.gpus.len(),
        info.volumes.len()
    );
}
