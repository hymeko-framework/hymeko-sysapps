//! Windows scans read directory records in batches, never the contents of files.
use std::{
    ffi::{OsStr, OsString},
    io,
    mem::offset_of,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};
use windows_sys::Win32::{
    Foundation::{
        CloseHandle, ERROR_INVALID_FUNCTION, ERROR_INVALID_PARAMETER, ERROR_NO_MORE_FILES,
        ERROR_NOT_SUPPORTED, HANDLE, INVALID_HANDLE_VALUE,
    },
    Storage::FileSystem::*,
    System::WindowsProgramming::DRIVE_FIXED,
};

pub struct Drive {
    pub root: PathBuf,
    pub total: u64,
    pub free: u64,
}

fn wide(path: &OsStr) -> Vec<u16> {
    path.encode_wide().chain([0]).collect()
}

pub fn drives() -> Vec<Drive> {
    let mask = unsafe { GetLogicalDrives() };
    let mut list = vec![];
    for idx in 0..26 {
        if mask & (1 << idx) == 0 {
            continue;
        }
        let letter = (b'A' + idx) as char;
        let root = PathBuf::from(format!("{letter}:\\"));
        let path = wide(root.as_os_str());
        if unsafe { GetDriveTypeW(path.as_ptr()) } != DRIVE_FIXED {
            continue;
        }
        let (mut free, mut total) = (0, 0);
        if unsafe {
            GetDiskFreeSpaceExW(path.as_ptr(), std::ptr::null_mut(), &mut total, &mut free)
        } != 0
            && total > 0
        {
            list.push(Drive {
                root,
                total,
                free: free.min(total),
            });
        }
    }
    list
}

struct Directory(HANDLE);
impl Drop for Directory {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}

pub(crate) struct Entry {
    pub name: OsString,
    pub directory: bool,
    pub reparse: bool,
    pub file_id: Option<u128>,
    pub logical: u64,
    pub allocated: Option<u64>,
}

fn invalid() -> io::Error {
    io::Error::from(io::ErrorKind::InvalidData)
}

impl Directory {
    fn open(path: &Path) -> io::Result<Self> {
        let mut name = wide(path.as_os_str());
        if matches!(path.components().next(),Some(std::path::Component::Prefix(p)) if matches!(p.kind(),std::path::Prefix::Disk(_)))
        {
            name.splice(0..0, r"\\?\".encode_utf16());
        }
        let h = unsafe {
            CreateFileW(
                name.as_ptr(),
                FILE_LIST_DIRECTORY | FILE_READ_ATTRIBUTES,
                FILE_SHARE_DELETE | FILE_SHARE_READ | FILE_SHARE_WRITE,
                std::ptr::null(),
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
                std::ptr::null_mut(),
            )
        };
        if h == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        let dir = Self(h);
        let mut tag = FILE_ATTRIBUTE_TAG_INFO::default();
        if unsafe {
            GetFileInformationByHandleEx(
                h,
                FileAttributeTagInfo,
                (&raw mut tag).cast(),
                size_of_val(&tag) as u32,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        if tag.FileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(io::Error::other("Átirányított könyvtár"));
        }
        Ok(dir)
    }
}

pub(crate) struct Reader {
    words: Vec<u64>,
}

impl Reader {
    pub fn new() -> Self {
        Self {
            words: vec![0; 8192],
        }
    }
    pub fn list(
        &mut self,
        path: &Path,
        cancel: &AtomicBool,
        mut visit: impl FnMut(Entry),
    ) -> io::Result<()> {
        let dir = Directory::open(path)?;
        let mut class = FileIdExtdDirectoryRestartInfo;
        let len = self.words.len() * 8;
        let ptr = self.words.as_mut_ptr().cast::<u8>();
        while !cancel.load(Ordering::Relaxed) {
            if unsafe { GetFileInformationByHandleEx(dir.0, class, ptr.cast(), len as u32) } == 0 {
                let error = io::Error::last_os_error();
                match error.raw_os_error().map(|e| e as u32) {
                    Some(ERROR_NO_MORE_FILES) => return Ok(()),
                    Some(
                        ERROR_INVALID_FUNCTION | ERROR_NOT_SUPPORTED | ERROR_INVALID_PARAMETER,
                    ) if class == FileIdExtdDirectoryRestartInfo => {
                        return fallback(path, cancel, visit);
                    }
                    _ => return Err(error),
                }
            }
            class = FileIdExtdDirectoryInfo;
            let mut off = 0;
            loop {
                // NextEntryOffset and FileNameLength are bytes. Validate both
                // before making a slice into the variable-length record.
                let head = offset_of!(FILE_ID_EXTD_DIR_INFO, FileName);
                if len - off < size_of::<FILE_ID_EXTD_DIR_INFO>() {
                    return Err(invalid());
                }
                let record = unsafe {
                    ptr.add(off)
                        .cast::<FILE_ID_EXTD_DIR_INFO>()
                        .read_unaligned()
                };
                let step = record.NextEntryOffset as usize;
                let width = if step == 0 { len - off } else { step };
                let bytes = record.FileNameLength as usize;
                if width > len - off
                    || width < head
                    || !width.is_multiple_of(2)
                    || bytes > width - head
                    || !bytes.is_multiple_of(2)
                    || bytes == 0
                {
                    return Err(invalid());
                }
                let name = unsafe {
                    std::slice::from_raw_parts(ptr.add(off + head).cast::<u16>(), bytes / 2)
                };
                if name != [46] && name != [46, 46] {
                    let id = u128::from_le_bytes(record.FileId.Identifier);
                    visit(Entry {
                        name: OsString::from_wide(name),
                        directory: record.FileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0,
                        reparse: record.FileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0,
                        logical: record.EndOfFile.max(0) as u64,
                        allocated: u64::try_from(record.AllocationSize).ok(),
                        file_id: (id != 0 && id != u128::MAX).then_some(id),
                    });
                }
                if step == 0 {
                    break;
                }
                off += step;
            }
        }
        Ok(())
    }
}

fn fallback(path: &Path, cancel: &AtomicBool, mut visit: impl FnMut(Entry)) -> io::Result<()> {
    use std::os::windows::fs::MetadataExt;
    for item in std::fs::read_dir(path)? {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let item = item?;
        let info = item.metadata()?;
        visit(Entry {
            name: item.file_name(),
            directory: info.is_dir(),
            reparse: info.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0,
            file_id: None,
            logical: info.file_size(),
            allocated: None,
        });
    }
    Ok(())
}
