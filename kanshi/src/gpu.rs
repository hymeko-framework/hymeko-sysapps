//! Windows GPU engine counters. Sampled only while the unit view is open.
use std::collections::BTreeMap;
use std::ptr::{null, null_mut};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};
use winapi::{Interface, shared::dxgi::*};
use windows_sys::Win32::System::Performance::*;

#[derive(Default)]
pub struct Adapter {
    pub name: String,
    pub engines: BTreeMap<u32, (String, f64)>,
}

pub struct Reading {
    pub at: Instant,
    pub adapters: Vec<Adapter>,
}

type Names = BTreeMap<u64, (String, u64)>;

pub fn adapters() -> Names {
    let mut names = Names::new();
    let mut raw = null_mut();
    // DXGI owns the adapter LUID used in PDH instance names.
    unsafe {
        if CreateDXGIFactory1(&IDXGIFactory1::uuidof(), &mut raw) < 0 {
            return names;
        }
        let factory = raw.cast::<IDXGIFactory1>();
        for index in 0..64 {
            let mut adapter = null_mut();
            if (*factory).EnumAdapters1(index, &mut adapter) < 0 {
                break;
            }
            let mut desc: DXGI_ADAPTER_DESC1 = std::mem::zeroed();
            let ok = (*adapter).GetDesc1(&mut desc) >= 0;
            (*adapter).Release();
            if !ok || desc.Flags & 2 != 0 {
                continue;
            }
            let n = desc
                .Description
                .iter()
                .position(|&x| x == 0)
                .unwrap_or(desc.Description.len());
            let id =
                ((desc.AdapterLuid.HighPart as u64) << 32) | u64::from(desc.AdapterLuid.LowPart);
            names.insert(
                id,
                (
                    String::from_utf16_lossy(&desc.Description[..n]),
                    desc.DedicatedVideoMemory as u64,
                ),
            );
        }
        (*factory).Release();
    }
    names
}

fn instance(name: &str) -> Option<(u64, u32, u32, &str)> {
    let (_, suffix) = name.split_once("luid_")?;
    let (address, rest) = suffix.split_once("_phys_")?;
    let (hi, lo) = address.split_once('_')?;
    let hex = |s: &str| u32::from_str_radix(s.strip_prefix("0x")?, 16).ok();
    let id = (u64::from(hex(hi)?) << 32) | u64::from(hex(lo)?);
    let (device, engine) = rest.split_once("_eng_")?;
    let (engine, kind) = engine.split_once("_engtype_")?;
    Some((
        id,
        device.parse().ok()?,
        engine.parse().ok()?,
        kind.split('#').next()?,
    ))
}

fn group<'a>(names: &Names, rows: impl Iterator<Item = (&'a str, f64)>) -> Vec<Adapter> {
    let mut devices = BTreeMap::new();
    for (name, load) in rows {
        if !load.is_finite() || load < 0. {
            continue;
        }
        let Some((id, device, engine, kind)) = instance(name) else {
            continue;
        };
        if !names.is_empty() && !names.contains_key(&id) {
            continue;
        }
        let gpu = devices.entry((id, device)).or_insert_with(|| Adapter {
            name: names
                .get(&id)
                .map(|(name, _)| name.clone())
                .unwrap_or_else(|| format!("GPU {id:08X}")),
            ..Default::default()
        });
        let item = gpu
            .engines
            .entry(engine)
            .or_insert_with(|| (kind.to_owned(), 0.));
        item.1 = (item.1 + load).min(100.);
    }
    devices.into_values().collect()
}

struct Query(PDH_HQUERY, PDH_HCOUNTER, Vec<u64>);
impl Drop for Query {
    fn drop(&mut self) {
        unsafe {
            PdhCloseQuery(self.0);
        }
    }
}

fn status(code: u32) -> Result<(), String> {
    if code == 0 {
        Ok(())
    } else {
        Err(format!("PDH {code:#x}"))
    }
}

impl Query {
    fn open() -> Result<Self, String> {
        let mut h = null_mut();
        let path: Vec<_> = r"\GPU Engine(*)\Utilization Percentage"
            .encode_utf16()
            .chain([0])
            .collect();
        unsafe {
            status(PdhOpenQueryW(null(), 0, &mut h))?;
            let mut query = Self(h, null_mut(), vec![0; 8192]);
            status(PdhAddEnglishCounterW(h, path.as_ptr(), 0, &mut query.1))?;
            status(PdhCollectQueryData(h))?;
            Ok(query)
        }
    }

    fn sample(&mut self, names: &Names) -> Result<Reading, String> {
        unsafe {
            status(PdhCollectQueryData(self.0))?;
        }
        let mut count = 0;
        loop {
            let mut bytes = (self.2.len() * 8) as u32;
            let ptr = self.2.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
            let code = unsafe {
                PdhGetFormattedCounterArrayW(self.1, PDH_FMT_DOUBLE, &mut bytes, &mut count, ptr)
            };
            if code == PDH_MORE_DATA {
                let need = (bytes as usize).max(self.2.len() * 16);
                if need > 32 * 1024 * 1024 {
                    return Err("GPU counter array limit".into());
                }
                self.2.resize(need.div_ceil(8), 0);
                continue;
            }
            status(code)?;
            let end = ptr as usize + self.2.len() * 8;
            if count as usize > self.2.len() * 8 / size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>() {
                return Err("GPU counter count".into());
            }
            // PDH places the UTF-16 instance strings in the same caller-owned buffer.
            let rows = unsafe { std::slice::from_raw_parts(ptr, count as usize) };
            let values: Vec<_> = rows
                .iter()
                .filter_map(|row| {
                    if !matches!(
                        row.FmtValue.CStatus,
                        PDH_CSTATUS_VALID_DATA | PDH_CSTATUS_NEW_DATA
                    ) {
                        return None;
                    }
                    let name = row.szName as usize;
                    if name < ptr as usize || name >= end || !name.is_multiple_of(2) {
                        return None;
                    }
                    let buf = unsafe {
                        std::slice::from_raw_parts(row.szName, ((end - name) / 2).min(1024))
                    };
                    let len = buf.iter().position(|&c| c == 0)?;
                    Some((String::from_utf16_lossy(&buf[..len]), unsafe {
                        row.FmtValue.Anonymous.doubleValue
                    }))
                })
                .collect();
            let adapters = group(names, values.iter().map(|(name, v)| (name.as_str(), *v)));
            return Ok(Reading {
                at: Instant::now(),
                adapters,
            });
        }
    }
}

pub struct Feed {
    pub updates: Receiver<Result<Reading, String>>,
    _stop: mpsc::Sender<()>,
}
impl Feed {
    pub fn spawn(ctx: eframe::egui::Context) -> Self {
        let (send, updates) = mpsc::sync_channel(1);
        let (stop, signal) = mpsc::channel();
        std::thread::spawn(move || {
            let names = adapters();
            let mut pdh = match Query::open() {
                Ok(q) => q,
                Err(e) => {
                    let _ = send.send(Err(e));
                    ctx.request_repaint();
                    return;
                }
            };
            while matches!(
                signal.recv_timeout(Duration::from_secs(1)),
                Err(mpsc::RecvTimeoutError::Timeout)
            ) {
                let _ = send.try_send(pdh.sample(&names));
                ctx.request_repaint();
            }
        });
        Self {
            updates,
            _stop: stop,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sums_processes_per_engine_not_across_adapters() {
        let rows = [
            (
                "pid_5_luid_0x00000000_0x00000001_phys_0_eng_0_engtype_3D",
                32.,
            ),
            (
                "pid_7_luid_0x00000000_0x00000001_phys_0_eng_0_engtype_3D",
                41.,
            ),
            (
                "pid_9_luid_0x00000000_0x00000001_phys_0_eng_1_engtype_Copy",
                15.,
            ),
            (
                "pid_7_luid_0x00000000_0x00000002_phys_0_eng_0_engtype_3D",
                65.,
            ),
            ("invalid", 100.),
        ];
        let gpu = group(&Names::new(), rows.into_iter());
        assert_eq!(gpu.len(), 2);
        assert_eq!(gpu[0].engines[&0].1, 73.);
        assert_eq!(gpu[0].engines[&1].1, 15.);
        assert_eq!(gpu[1].engines[&0].1, 65.);
    }
    #[test]
    #[ignore = "requires WDDM GPU engine counters"]
    fn installed_gpus() {
        let names = adapters();
        let mut query = Query::open().unwrap();
        std::thread::sleep(Duration::from_millis(1100));
        let reading = query.sample(&names).unwrap();
        assert!(!reading.adapters.is_empty());
        for a in reading.adapters {
            println!(
                "{}: {} engines, peak {:.2}%",
                a.name,
                a.engines.len(),
                a.engines.values().map(|v| v.1).fold(0., f64::max)
            );
            assert!(a.engines.values().all(|v| (0.0..=100.0).contains(&v.1)));
        }
    }
}
