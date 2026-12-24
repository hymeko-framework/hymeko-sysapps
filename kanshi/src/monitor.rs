use crate::platform::Collector;
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Id {
    pub pid: u32,
    pub started: u64,
}

#[derive(Default, Debug)]
pub struct Process {
    pub id: Id,
    pub name: String,
    pub parent: u32,
    pub session: u32,
    pub cpu_time: u64,
    pub read: u64,
    pub written: u64,
    pub resident: u64,
    pub private: u64,
    pub handles: u32,
    pub threads: u32,
    pub cpu: Option<f64>,
    pub io: Option<f64>,
}

#[derive(Clone, Copy)]
pub struct Counters {
    pub total: u64,
    pub idle: u64,
}

pub struct Raw {
    pub at: Instant,
    pub cores: Vec<Counters>,
    pub processes: Vec<Process>,
    pub physical: u64,
    pub used: u64,
}

pub struct Snapshot {
    pub raw: Raw,
    pub cpu: Option<f64>,
    pub loads: Vec<f64>,
    pub index: HashMap<u32, usize>,
    pub io: f64,
    pub interval: Duration,
}

impl Snapshot {
    pub fn new(mut raw: Raw, old: Option<&Self>) -> Self {
        let index = raw
            .processes
            .iter()
            .enumerate()
            .map(|(i, p)| (p.id.pid, i))
            .collect();
        let mut loads = Vec::new();
        let mut io = 0.;
        let mut interval = Duration::ZERO;
        let cpu = old.and_then(|last| {
            interval = raw.at.checked_duration_since(last.raw.at)?;
            if interval.is_zero() || raw.cores.len() != last.raw.cores.len() {
                return None;
            }
            let (mut capacity, mut work) = (0, 0);
            for (prev, cur) in last.raw.cores.iter().zip(&raw.cores) {
                let elapsed = cur.total.checked_sub(prev.total)?;
                let busy = elapsed.checked_sub(cur.idle.checked_sub(prev.idle)?)?;
                if elapsed == 0 {
                    return None;
                }
                loads.push(100. * busy as f64 / elapsed as f64);
                capacity += elapsed;
                work += busy;
            }
            if capacity == 0 {
                return None;
            }
            for p in &mut raw.processes {
                let Some(before) = last.find(p.id) else {
                    continue;
                };
                p.cpu = p
                    .cpu_time
                    .checked_sub(before.cpu_time)
                    .map(|d| 100. * d as f64 / capacity as f64);
                if let (Some(r), Some(w)) = (
                    p.read.checked_sub(before.read),
                    p.written.checked_sub(before.written),
                ) {
                    let rate = (r as f64 + w as f64) / interval.as_secs_f64();
                    p.io = Some(rate);
                    io += rate;
                }
            }
            Some(100. * work as f64 / capacity as f64)
        });
        if cpu.is_none() {
            loads.clear();
        }
        Self {
            raw,
            cpu,
            loads,
            index,
            io,
            interval,
        }
    }

    pub fn find(&self, id: Id) -> Option<&Process> {
        self.index
            .get(&id.pid)
            .map(|&i| &self.raw.processes[i])
            .filter(|p| p.id == id)
    }

    pub fn parent(&self, p: &Process) -> Option<&Process> {
        let parent = &self.raw.processes[*self.index.get(&p.parent)?];
        (parent.id != p.id && parent.id.started <= p.id.started).then_some(parent)
    }

    pub fn memory_pct(&self) -> f64 {
        100. * self.raw.used as f64 / self.raw.physical.max(1) as f64
    }

    pub fn tree(&self, sorted: &[usize], collapsed: &HashSet<Id>) -> Vec<(usize, usize)> {
        let mut children = HashMap::<_, Vec<_>>::new();
        let mut roots = vec![];
        for &i in sorted {
            if let Some(parent) = self.parent(&self.raw.processes[i]) {
                children.entry(parent.id).or_default().push(i);
            } else {
                roots.push((i, 0));
            }
        }
        roots.reverse();
        let mut visited = HashSet::new();
        let mut out = vec![];
        while let Some((i, depth)) = roots.pop() {
            let id = self.raw.processes[i].id;
            if !visited.insert(id) {
                continue;
            }
            out.push((i, depth));
            if !collapsed.contains(&id)
                && let Some(sub) = children.get(&id)
            {
                roots.extend(sub.iter().rev().map(|&j| (j, depth + 1)));
            }
        }
        out
    }
}

type Update = Result<Arc<Snapshot>, String>;

pub struct Feed {
    latest: Arc<Mutex<Option<Update>>>,
    wake: mpsc::Sender<Duration>,
}

impl Feed {
    pub fn start(ctx: eframe::egui::Context, period: Duration) -> Self {
        let (wake, commands) = mpsc::channel();
        let latest = Arc::new(Mutex::new(None));
        let slot = latest.clone();
        std::thread::Builder::new()
            .name("system-sampler".into())
            .spawn(move || {
                let mut reader = Collector::default();
                let mut prev: Option<Arc<Snapshot>> = None;
                let mut delay = period;
                loop {
                    let update = reader
                        .snapshot()
                        .map(|raw| {
                            let next = Arc::new(Snapshot::new(raw, prev.as_deref()));
                            prev = Some(next.clone());
                            next
                        })
                        .map_err(|e| e.to_string());
                    *slot.lock().unwrap() = Some(update);
                    ctx.request_repaint();
                    match commands.recv_timeout(delay) {
                        Err(mpsc::RecvTimeoutError::Disconnected) => return,
                        Err(mpsc::RecvTimeoutError::Timeout) => (),
                        Ok(d) => delay = d,
                    }
                }
            })
            .expect("start system sampler");
        Self { latest, wake }
    }

    pub fn poll(&self) -> Option<Update> {
        self.latest.lock().unwrap().take()
    }
    pub fn refresh(&self, period: Duration) {
        let _ = self.wake.send(period);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn raw(t: Instant, ticks: u64, started: u64) -> Raw {
        Raw {
            at: t,
            cores: vec![
                Counters {
                    total: ticks,
                    idle: ticks / 2,
                },
                Counters {
                    total: ticks,
                    idle: ticks,
                },
            ],
            processes: vec![Process {
                id: Id { pid: 42, started },
                cpu_time: ticks / 2,
                read: ticks,
                ..Default::default()
            }],
            physical: 100,
            used: 60,
        }
    }
    #[test]
    fn idle_is_in_kernel_time_and_rates_use_real_interval() {
        let t = Instant::now();
        let a = Snapshot::new(raw(t, 100, 1), None);
        assert!(a.cpu.is_none());
        let b = Snapshot::new(raw(t + Duration::from_secs(2), 200, 1), Some(&a));
        assert_eq!(b.cpu, Some(25.));
        assert_eq!(b.loads, [50., 0.]);
        assert_eq!(b.raw.processes[0].cpu, Some(25.));
        assert_eq!(b.io, 50.);
        assert_eq!(b.memory_pct(), 60.);
    }
    #[test]
    fn no_false_activity_or_selection_after_pid_reuse() {
        let t = Instant::now();
        let a = Snapshot::new(raw(t, 100, 1), None);
        let b = Snapshot::new(raw(t + Duration::from_secs(1), 200, 2), Some(&a));
        assert!(b.find(a.raw.processes[0].id).is_none());
        assert_eq!(b.raw.processes[0].cpu, None);
        assert_eq!(b.raw.processes[0].io, None);
        let c = Snapshot::new(raw(t + Duration::from_secs(2), 10, 2), Some(&b));
        assert!(c.cpu.is_none());
    }
    #[test]
    fn real_snapshot_includes_the_monitor_and_protected_entries() {
        let mut c = Collector::default();
        let a = Snapshot::new(c.snapshot().unwrap(), None);
        std::thread::sleep(Duration::from_millis(300));
        let b = Snapshot::new(c.snapshot().unwrap(), Some(&a));
        let p = &b.raw.processes[b.index[&std::process::id()]];
        assert!(b.index.contains_key(&4));
        assert!(b.cpu.is_some_and(|x| (0.0..=100.0).contains(&x)));
        assert!(p.cpu.is_some() && p.resident > 0);
        assert!(crate::platform::path(p.id).unwrap().exists());
        assert!(!crate::platform::permitted(p.id, p.session));
        println!(
            "{} logical processors, {} processes, {:.2}% CPU",
            b.loads.len(),
            b.index.len(),
            b.cpu.unwrap()
        );
    }
}
