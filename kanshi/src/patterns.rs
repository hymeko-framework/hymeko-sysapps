//! Build a graph only on request, off the sampling and painting paths.
use crate::monitor::Snapshot;
use std::fmt::Write;

pub const BUSY: &str = "query {}
cpu {}
^@observation <usage> {
    cores ?load;
    (+ ?parent, + ?worker, - cpu);
}
^check (?load > 0.25);";

pub const CHILDREN: &str = "query {}
^@launch <spawn> { (+ ?parent, - ?child); }";

pub struct Analysis {
    pub source: String,
    pub result: String,
}

pub fn analyze(data: &Snapshot, query: &str) -> Analysis {
    let mut source = String::from("snapshot {}\ncpu {}\n");
    for p in &data.raw.processes {
        writeln!(source, "p{} {{}}", p.id.pid).unwrap();
    }
    let mut names = Vec::new();
    for p in &data.raw.processes {
        let Some(parent) = data.parent(p) else {
            continue;
        };
        let pid = p.id.pid;
        let pp = parent.id.pid;
        writeln!(source, "@s{pid} <spawn> {{ (+ p{pp}, - p{pid}); }}").unwrap();
        if let Some(percent) = p.cpu {
            let cores = percent * data.loads.len() as f64 / 100.;
            writeln!(
                source,
                "@u{pid} <usage> {{ cores {cores:.6}; (+ p{pp}, + p{pid}, - cpu); }}"
            )
            .unwrap();
        }
    }
    let output = hymeko_sysapps::query(&source, query).unwrap_or_else(|e| format!("Error: {e}"));
    // Names are decorations, never interpolated into the parsed program.
    for row in output.lines() {
        let mut line = Vec::new();
        for field in row.split(", ") {
            let process = field
                .split_once(" = p")
                .and_then(|(_, id)| id.parse().ok())
                .and_then(|pid: u32| data.index.get(&pid));
            match process {
                Some(&i) => line.push(format!("{field} ({})", data.raw.processes[i].name)),
                None => line.push(field.to_owned()),
            }
        }
        names.push(line.join("   "));
    }
    Analysis {
        source,
        result: names.join("\n"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monitor::{Counters, Id, Process, Raw};
    use std::time::{Duration, Instant};
    #[test]
    fn only_observed_parent_links_and_busy_children_match() {
        let t = Instant::now();
        let raw = |elapsed| Raw {
            at: t + Duration::from_secs(elapsed),
            cores: vec![Counters {
                total: elapsed * 100,
                idle: 40 * elapsed,
            }],
            physical: 1,
            used: 1,
            processes: vec![
                Process {
                    id: Id { pid: 7, started: 1 },
                    name: "runner".into(),
                    ..Default::default()
                },
                Process {
                    id: Id { pid: 8, started: 3 },
                    name: "encoder".into(),
                    parent: 7,
                    cpu_time: 60 * elapsed,
                    ..Default::default()
                },
                Process {
                    id: Id { pid: 9, started: 2 },
                    name: "orphan".into(),
                    parent: 8,
                    ..Default::default()
                },
            ],
        };
        let first = Snapshot::new(raw(0), None);
        let snapshot = Snapshot::new(raw(1), Some(&first));
        let analysis = analyze(&snapshot, BUSY);
        assert!(
            analysis.result.contains("p8 (encoder)"),
            "{}",
            analysis.result
        );
        assert!(!analysis.source.contains("encoder"));
        assert!(!analysis.source.contains("@s9 "));
        assert_eq!(analyze(&snapshot, CHILDREN).result.lines().count(), 1);
    }

    #[test]
    fn query_on_live_windows_graph() {
        let mut reader = crate::platform::Collector::default();
        let a = Snapshot::new(reader.snapshot().unwrap(), None);
        std::thread::sleep(Duration::from_millis(250));
        let b = Snapshot::new(reader.snapshot().unwrap(), Some(&a));
        let expected = b
            .raw
            .processes
            .iter()
            .filter(|p| b.parent(p).is_some())
            .count();
        let rows = analyze(&b, CHILDREN);
        assert_eq!(rows.result.lines().count(), expected);
        let busy = analyze(&b, BUSY);
        assert!(!busy.result.starts_with("Error:"), "{}", busy.result);
        let hot = b
            .raw
            .processes
            .iter()
            .filter(|p| {
                b.parent(p).is_some()
                    && p.cpu
                        .is_some_and(|x| (x * b.loads.len() as f64 * 10000.).round() > 250000.)
            })
            .count();
        assert_eq!(
            if busy.result == "(no matches)" {
                0
            } else {
                busy.result.lines().count()
            },
            hot
        );
    }
}
