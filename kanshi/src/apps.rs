//! Public catalog references are descriptive only. No path, executable,
//! hash, PID or local notes are included in a lookup.
use scraper::{Html, Selector};
use std::{
    collections::BTreeMap,
    io,
    path::{Path, PathBuf},
    time::Duration,
};
use windows_sys::Win32::Storage::FileSystem::*;

pub struct Version {
    pub description: String,
    pub company: String,
    pub product: String,
    pub number: String,
}

pub fn metadata(path: &Path) -> Option<Version> {
    use std::os::windows::ffi::OsStrExt;
    let file: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
    let bytes = unsafe { GetFileVersionInfoSizeW(file.as_ptr(), std::ptr::null_mut()) };
    if bytes == 0 || bytes > 8 * 1024 * 1024 {
        return None;
    }
    let mut buffer = vec![0u32; (bytes as usize).div_ceil(4)];
    if unsafe { GetFileVersionInfoW(file.as_ptr(), 0, bytes, buffer.as_mut_ptr().cast()) } == 0 {
        return None;
    }
    let lookup = |key: &str| {
        let key: Vec<_> = key.encode_utf16().chain([0]).collect();
        let mut ptr = std::ptr::null_mut();
        let mut len = 0u32;
        // The API returns a borrowed pointer into the version resource.
        if unsafe { VerQueryValueW(buffer.as_ptr().cast(), key.as_ptr(), &mut ptr, &mut len) } == 0
        {
            return None;
        }
        let offset = (ptr as usize).checked_sub(buffer.as_ptr() as usize)?;
        if !offset.is_multiple_of(2) || offset.checked_add(len as usize * 2)? > buffer.len() * 4 {
            return None;
        }
        Some(unsafe { std::slice::from_raw_parts(ptr.cast::<u16>(), len as usize) })
    };
    let mut langs = vec![];
    if let Some(raw) = lookup(r"\VarFileInfo\Translation") {
        // Translation lengths are bytes, unlike StringFileInfo lengths.
        for pair in raw[..raw.len() / 2].chunks_exact(2).take(16) {
            langs.push(format!("{:04x}{:04x}", pair[0], pair[1]));
        }
    }
    langs.extend(["040904b0".into(), "040904e4".into()]);
    let value = |field: &str| {
        langs
            .iter()
            .find_map(|lang| {
                let s = lookup(&format!(r"\StringFileInfo\{lang}\{field}"))?;
                let text = String::from_utf16_lossy(&s[..s.len().min(500)]);
                let text = text.trim_end_matches('\0').trim();
                (!text.is_empty()).then(|| text.to_owned())
            })
            .unwrap_or_default()
    };
    Some(Version {
        description: value("FileDescription"),
        company: value("CompanyName"),
        product: value("ProductName"),
        number: value("FileVersion"),
    })
}

#[derive(Default)]
pub struct Local {
    file: Option<PathBuf>,
    notes: BTreeMap<String, String>,
    unavailable: bool,
}
impl Local {
    pub fn load() -> Self {
        let path = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .map(|p| p.join("HyMeKo").join("Kanshi").join("local-apps.tsv"));
        Self::read(path)
    }
    fn read(file: Option<PathBuf>) -> Self {
        let mut data = Self {
            file,
            ..Default::default()
        };
        if let Some(path) = &data.file {
            match std::fs::read_to_string(path) {
                Ok(raw) => {
                    for line in raw.lines() {
                        if let Some((path, note)) = line.split_once('\t') {
                            data.notes.insert(path.to_owned(), note.to_owned());
                        } else if !line.is_empty() {
                            data.unavailable = true;
                        }
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => (),
                Err(_) => data.unavailable = true,
            }
        } else {
            data.unavailable = true;
        }
        data
    }
    fn key(path: &Path) -> String {
        path.to_string_lossy().to_lowercase()
    }
    pub fn automatic(path: &Path) -> bool {
        let key = Self::key(path);
        path.file_name()
            .and_then(|v| v.to_str())
            .is_some_and(|s| s.eq_ignore_ascii_case("kanshi.exe"))
            || [
                r"\target\debug\",
                r"\target\release\",
                r"\hymeko_framework\",
                r"\nagare\",
                r"\hymeko-sysapps\",
            ]
            .iter()
            .any(|dir| key.contains(dir))
    }
    pub fn note(&self, path: &Path) -> Option<&str> {
        self.notes.get(&Self::key(path)).map(String::as_str)
    }
    pub fn save(&mut self, path: &Path, note: Option<&str>) -> io::Result<()> {
        if self.unavailable {
            return Err(io::Error::other("Local catalog unavailable"));
        }
        let file = self.file.as_ref().unwrap();
        let key = Self::key(path);
        if key.contains(['\n', '\r', '\t']) {
            return Err(io::Error::other("Invalid local path"));
        }
        let mut next = self.notes.clone();
        if let Some(note) = note {
            next.insert(key, note.replace(['\r', '\n', '\t'], " "));
        } else {
            next.remove(&key);
        }
        let mut content = String::new();
        for (path, text) in &next {
            content.push_str(&format!("{path}\t{text}\n"));
        }
        std::fs::create_dir_all(file.parent().unwrap())?;
        let temp = file.with_extension(format!("{}.tmp", std::process::id()));
        std::fs::write(&temp, content)?;
        std::fs::rename(temp, file)?;
        self.notes = next;
        Ok(())
    }
    pub fn public_name(&self, path: &Path) -> Option<String> {
        if self.unavailable || Self::automatic(path) || self.note(path).is_some() {
            return None;
        }
        let name = path.file_name()?.to_str()?.to_ascii_lowercase();
        if name.len() > 100
            || !name.ends_with(".exe")
            || name.starts_with('.')
            || name.contains("..")
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        {
            return None;
        }
        Some(name)
    }
}

#[derive(Clone, Copy)]
pub enum Source {
    FileNet,
    Neuber,
}
impl Source {
    pub const ALL: [Self; 2] = [Self::FileNet, Self::Neuber];
    pub fn title(self) -> &'static str {
        match self {
            Self::FileNet => "File.net",
            Self::Neuber => "Neuber",
        }
    }
    pub fn url(self, name: &str) -> String {
        let base = match self {
            Self::FileNet => "https://www.file.net/process/",
            Self::Neuber => "https://www.neuber.com/taskmanager/process/",
        };
        format!("{base}{name}.html")
    }
    fn extract(self, name: &str, html: &str) -> Option<String> {
        let doc = Html::parse_document(html);
        let text = |selector: &str| {
            let sel = Selector::parse(selector).ok()?;
            let element = doc.select(&sel).next()?;
            let raw = element
                .value()
                .attr("content")
                .map(str::to_owned)
                .unwrap_or_else(|| element.text().collect::<String>());
            Some(raw.split_whitespace().collect::<Vec<_>>().join(" "))
        };
        if !text("h1")?
            .to_ascii_lowercase()
            .split(|c: char| !c.is_ascii_alphanumeric() && !matches!(c, '.' | '-' | '_'))
            .any(|token| token.trim_end_matches('.') == name)
        {
            return None;
        }
        let value = match self {
            Self::FileNet => text("div[itemprop=description] p").or_else(|| text("p:has(dfn)"))?,
            Self::Neuber => text("meta[name=description]")?,
        };
        let excerpt = value.split_once(". ").map_or(value.as_str(), |(s, _)| s);
        if excerpt.len() < 8 {
            return None;
        }
        let words: Vec<_> = excerpt.split_whitespace().take(23).collect();
        Some(format!(
            "{}{}",
            words.join(" ").trim_end_matches('.'),
            if excerpt.split_whitespace().count() > 23 {
                "…"
            } else {
                "."
            }
        ))
    }
}

pub type References = [Result<String, String>; 2];
pub fn lookup(name: &str) -> References {
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
    let agent = ureq::Agent::config_builder()
        .https_only(true)
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(15)))
        .tls_config(
            TlsConfig::builder()
                .provider(TlsProvider::NativeTls)
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
        .user_agent("HyMeKo-Kanshi/0.1")
        .build()
        .new_agent();
    let request = |source: Source| {
        let mut res = agent
            .get(source.url(name))
            .call()
            .map_err(|e| e.to_string())?;
        if !res.status().is_success() {
            return Err(res.status().to_string());
        }
        let bytes = res
            .body_mut()
            .with_config()
            .limit(512 * 1024)
            .read_to_vec()
            .map_err(|e| e.to_string())?;
        let body = match std::str::from_utf8(&bytes) {
            Ok(s) => std::borrow::Cow::Borrowed(s),
            Err(_) => encoding_rs::WINDOWS_1252.decode(&bytes).0,
        };
        source
            .extract(name, &body)
            .ok_or_else(|| "No description".to_owned())
    };
    std::thread::scope(|scope| {
        let jobs = Source::ALL.map(|s| scope.spawn(move || request(s)));
        jobs.map(|job| {
            job.join()
                .unwrap_or_else(|_| Err("Lookup interrupted".into()))
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_override_survives_reload_and_never_uses_basename_alone() {
        let file = std::env::temp_dir().join(format!("kanshi-notes-{}.tsv", std::process::id()));
        let mut db = Local::read(Some(file.clone()));
        let private = Path::new(r"C:\demo\worker.exe");
        db.save(private, Some("Local worker")).unwrap();
        db = Local::read(Some(file.clone()));
        assert!(db.public_name(private).is_none());
        assert_eq!(db.note(private), Some("Local worker"));
        assert_eq!(
            db.public_name(Path::new(r"C:\tools\Worker.exe")).as_deref(),
            Some("worker.exe")
        );
        assert!(
            db.public_name(Path::new(r"C:\dev\target\release\demo.exe"))
                .is_none()
        );
        assert!(db.public_name(Path::new("x?leak.exe")).is_none());
        db.save(private, None).unwrap();
        std::fs::remove_file(file).unwrap();
    }
    #[test]
    fn parse_reference_as_text_and_check_identity() {
        let sample = r#"<h1>What is foo.exe?</h1><div itemprop="description"><p>Example &amp; <em>test</em>. Details here.</p></div>"#;
        assert_eq!(
            Source::FileNet.extract("foo.exe", sample).as_deref(),
            Some("Example & test.")
        );
        assert!(Source::FileNet.extract("bar.exe", sample).is_none());
        assert!(Source::FileNet.extract("oo.exe", sample).is_none());
        let meta = r#"<h1>foo.exe</h1><meta name="description" content="Some description. More.">"#;
        assert_eq!(
            Source::Neuber.extract("foo.exe", meta).as_deref(),
            Some("Some description.")
        );
    }
    #[test]
    fn windows_version_resource() {
        let info = metadata(
            &PathBuf::from(std::env::var_os("WINDIR").unwrap())
                .join("System32")
                .join("dwm.exe"),
        )
        .unwrap();
        assert!(!info.description.is_empty() && !info.company.is_empty());
    }
    #[test]
    #[ignore = "explicit external catalog smoke test using only a public Windows image name"]
    fn public_example() {
        let result = lookup("dwm.exe");
        for (source, description) in Source::ALL.into_iter().zip(&result) {
            println!(
                "{} lookup: {:?}",
                source.title(),
                description.as_ref().map(String::len)
            );
        }
        assert!(result.iter().all(Result::is_ok));
    }
}
