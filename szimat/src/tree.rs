//! The tree contains directory entries. Hard links point to the first
//! occurrence of the file, so storage belongs to a single node.
use crate::disk::{Entry, Reader};
use std::{
    collections::HashMap,
    ffi::OsString,
    io,
    ops::Range,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

pub type Id = usize;

#[derive(Debug)]
pub struct Node {
    pub name: OsString,
    pub parent: Id,
    pub kind: Kind,
    pub allocated: u64,
    pub logical: u64,
    pub files: u64,
    pub skipped: u32,
}

#[derive(Debug)]
pub enum Kind {
    Folder(Range<Id>),
    File,
    Link(Id),
    Reparse,
    Unreadable(String),
}

impl Node {
    pub fn children(&self) -> Range<Id> {
        match &self.kind {
            Kind::Folder(range) => range.clone(),
            _ => 0..0,
        }
    }
    pub fn folder(&self) -> bool {
        matches!(self.kind, Kind::Folder(_))
    }
    pub fn size(&self, logical: bool) -> u64 {
        if logical {
            self.logical
        } else {
            self.allocated
        }
    }
}

pub struct Tree {
    pub root: PathBuf,
    pub nodes: Vec<Node>,
    pub folders: u64,
    pub duplicates: u64,
    pub estimates: u64,
    pub duration: Duration,
}

#[derive(Default, Clone)]
pub struct Progress {
    pub path: PathBuf,
    pub files: u64,
    pub folders: u64,
    pub bytes: u64,
}

impl Tree {
    pub fn path(&self, mut id: Id) -> PathBuf {
        let mut parts = vec![];
        while id != 0 {
            let item = &self.nodes[id];
            parts.push(&item.name);
            id = item.parent;
        }
        let mut path = self.root.clone();
        path.extend(parts.into_iter().rev());
        path
    }

    pub fn ancestors(&self, mut id: Id) -> Vec<Id> {
        let mut out = vec![id];
        while id != 0 {
            id = self.nodes[id].parent;
            out.push(id)
        }
        out.reverse();
        out
    }

    fn add(&mut self, entry: Entry, parent: Id, seen: &mut HashMap<u128, Id>) -> u64 {
        let mut node = Node {
            name: entry.name,
            parent,
            kind: Kind::File,
            allocated: 0,
            logical: 0,
            files: 0,
            skipped: 0,
        };
        if entry.reparse {
            node.kind = Kind::Reparse;
            node.skipped = 1;
        } else if entry.directory {
            node.kind = Kind::Folder(0..0);
            self.folders += 1;
        } else {
            node.files = 1;
            node.logical = entry.logical;
            let id = self.nodes.len();
            // The scan stays on one volume because mount points are excluded.
            if let Some(first) = entry
                .file_id
                .map(|k| *seen.entry(k).or_insert(id))
                .filter(|&x| x != id)
            {
                node.kind = Kind::Link(first);
                self.duplicates += 1;
            } else {
                node.allocated = entry.allocated.unwrap_or(entry.logical);
                if entry.allocated.is_none() || entry.file_id.is_none() {
                    self.estimates += 1;
                }
            }
        }
        let size = node.allocated;
        self.nodes.push(node);
        size
    }

    pub fn scan(
        root: &Path,
        cancel: &AtomicBool,
        mut report: impl FnMut(Progress),
    ) -> io::Result<Self> {
        let start = Instant::now();
        let root = std::path::absolute(root)?;
        let mut tree = Self {
            nodes: vec![Node {
                name: root.as_os_str().to_owned(),
                parent: 0,
                kind: Kind::Folder(0..0),
                allocated: 0,
                logical: 0,
                files: 0,
                skipped: 0,
            }],
            root,
            folders: 1,
            duplicates: 0,
            estimates: 0,
            duration: Duration::ZERO,
        };
        let mut reader = Reader::new();
        let mut seen = HashMap::new();
        let mut parent = 0;
        let mut progress = Progress::default();
        let mut updated = Instant::now();
        // Breadth-first insertion keeps each sibling range contiguous.
        while parent < tree.nodes.len() {
            if cancel.load(Ordering::Relaxed) {
                return Err(io::ErrorKind::Interrupted.into());
            }
            if tree.nodes[parent].folder() {
                let path = tree.path(parent);
                let first = tree.nodes.len();
                let result = reader.list(&path, cancel, |entry| {
                    if !entry.directory && !entry.reparse {
                        progress.files += 1;
                    }
                    progress.bytes = progress
                        .bytes
                        .saturating_add(tree.add(entry, parent, &mut seen));
                    if tree.nodes.len().is_multiple_of(512)
                        && updated.elapsed() > Duration::from_millis(150)
                    {
                        progress.path = path.clone();
                        report(progress.clone());
                        updated = Instant::now();
                    }
                });
                progress.folders += 1;
                let end = tree.nodes.len();
                tree.nodes[parent].kind = Kind::Folder(first..end);
                if let Err(e) = result {
                    if parent == 0 && first == end {
                        return Err(e);
                    }
                    tree.nodes[parent].skipped += 1;
                    if first == end {
                        tree.nodes[parent].kind = Kind::Unreadable(e.to_string());
                    }
                }
                if updated.elapsed() > Duration::from_millis(150) {
                    progress.path = path;
                    report(progress.clone());
                    updated = Instant::now();
                }
            }
            parent += 1;
        }
        drop(seen);
        for id in (1..tree.nodes.len()).rev() {
            if id.is_multiple_of(4096) && cancel.load(Ordering::Relaxed) {
                return Err(io::ErrorKind::Interrupted.into());
            }
            let (before, tail) = tree.nodes.split_at_mut(id);
            let item = &tail[0];
            let parent = &mut before[item.parent];
            parent.allocated = parent.allocated.saturating_add(item.allocated);
            parent.logical = parent.logical.saturating_add(item.logical);
            parent.files += item.files;
            parent.skipped += item.skipped;
        }
        tree.duration = start.elapsed();
        Ok(tree)
    }

    pub fn sorted(&self, id: Id, logical: bool) -> Vec<Id> {
        let mut ids: Vec<_> = self.nodes[id].children().collect();
        ids.sort_unstable_by(|&a, &b| {
            self.nodes[b]
                .size(logical)
                .cmp(&self.nodes[a].size(logical))
                .then_with(|| self.nodes[a].name.cmp(&self.nodes[b].name))
        });
        ids
    }

    /// Keep a bounded set while inspecting the entire selected subtree.
    pub fn largest(&self, root: Id, filter: &str, logical: bool, problems: bool) -> Vec<Id> {
        use std::{cmp::Reverse, collections::BinaryHeap};
        let filter = filter.trim().to_lowercase();
        let mut todo = vec![root];
        let mut best = BinaryHeap::new();
        while let Some(id) = todo.pop() {
            let item = &self.nodes[id];
            if item.folder() {
                todo.extend(item.children());
            }
            if id == root {
                continue;
            }
            if problems {
                if !matches!(item.kind, Kind::Unreadable(_) | Kind::Reparse) {
                    continue;
                }
            } else if filter.is_empty() && !matches!(item.kind, Kind::File) {
                continue;
            }
            if !filter.is_empty() && !item.name.to_string_lossy().to_lowercase().contains(&filter) {
                continue;
            }
            best.push(Reverse((item.size(logical), id)));
            if best.len() > 1000 {
                best.pop();
            }
        }
        best.into_sorted_vec()
            .into_iter()
            .map(|Reverse((_, id))| id)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    #[test]
    fn known_tree_counts_each_hard_link_only_once() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/test-tree");
        fs::create_dir_all(path.join("mély/üres")).unwrap();
        fs::write(path.join("a.bin"), vec![0u8; 12345]).unwrap();
        fs::write(path.join("mély/b.txt"), vec![1u8; 6500]).unwrap();
        if !path.join("mély/also.bin").exists() {
            fs::hard_link(path.join("a.bin"), path.join("mély/also.bin")).unwrap();
        }
        let tree = Tree::scan(&path, &AtomicBool::new(false), |_| {}).unwrap();
        let root = &tree.nodes[0];
        assert_eq!(root.logical, 31190);
        assert_eq!(root.files, 3);
        assert_eq!(tree.folders, 3);
        assert_eq!(tree.duplicates, 1);
        assert_eq!(root.skipped, 0);
        let id = tree.largest(0, "also", false, false)[0];
        let Kind::Link(other) = tree.nodes[id].kind else {
            panic!("unrecognized hard link")
        };
        assert_eq!(tree.path(other), path.join("a.bin"));
        assert_eq!(tree.nodes[id].allocated, 0);
        assert_eq!(tree.ancestors(id).len(), 3);
        assert!(root.allocated >= 18845);
        assert_eq!(tree.largest(0, "", false, false).len(), 2);
        let logical = tree.sorted(0, true);
        assert!(tree.nodes[logical[0]].folder());
    }
    #[test]
    fn cancel_or_missing_root_never_reports_a_complete_scan() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"));
        assert_eq!(
            Tree::scan(path, &AtomicBool::new(true), |_| {})
                .err()
                .unwrap()
                .kind(),
            io::ErrorKind::Interrupted
        );
        assert!(
            Tree::scan(
                &path.join("does-not-exist"),
                &AtomicBool::new(false),
                |_| {}
            )
            .is_err()
        );
    }
}
