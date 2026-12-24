//! Windows counters and process actions. No elevation or debug privilege.
use crate::monitor::{Counters, Id, Process, Raw};
use ntapi::ntexapi::{
    NtQuerySystemInformation, SYSTEM_INFORMATION_CLASS, SYSTEM_PROCESS_INFORMATION,
    SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION as Cpu, SystemProcessInformation,
    SystemProcessorPerformanceInformation,
};
use std::io::{self, Error, ErrorKind};
use std::mem::{offset_of, size_of};
use std::time::Instant;
use windows_sys::Win32::{
    Foundation::{CloseHandle, FILETIME, HANDLE, HWND, LPARAM, STATUS_INFO_LENGTH_MISMATCH},
    System::{
        RemoteDesktop::ProcessIdToSessionId,
        SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
        Threading::*,
    },
    UI::WindowsAndMessaging::*,
};

#[derive(Default)]
pub struct Collector {
    // Word alignment is sufficient for the two native structures on x86-64.
    storage: Vec<u64>,
}

fn invalid(detail: impl std::fmt::Display) -> Error {
    Error::new(
        ErrorKind::InvalidData,
        format!("Invalid system information record ({detail})"),
    )
}

impl Collector {
    fn read(&mut self, kind: SYSTEM_INFORMATION_CLASS) -> io::Result<usize> {
        if self.storage.is_empty() {
            self.storage.resize(256 * 1024, 0);
        }
        loop {
            // Processor information takes an integral number of CPU records.
            let bytes = if kind == SystemProcessorPerformanceInformation {
                (unsafe { GetActiveProcessorCount(u16::MAX) } as usize) * size_of::<Cpu>()
            } else {
                self.storage.len() * 8
            };
            if bytes == 0 || bytes > self.storage.len() * 8 {
                return Err(invalid("CPU count"));
            }
            let mut used = 0;
            // Windows fills the owned buffer synchronously and returns its byte count.
            let status = unsafe {
                NtQuerySystemInformation(
                    kind,
                    self.storage.as_mut_ptr().cast(),
                    bytes as u32,
                    &mut used,
                )
            };
            if status == STATUS_INFO_LENGTH_MISMATCH {
                if kind == SystemProcessorPerformanceInformation {
                    return Err(invalid(format!("CPU size {bytes}, expected {used}")));
                }
                let more = bytes.saturating_mul(2).max(used as usize);
                if more > 256 * 1024 * 1024 {
                    return Err(invalid("buffer limit"));
                }
                self.storage.resize(more.div_ceil(8), 0);
                continue;
            }
            if status < 0 {
                return Err(Error::other(format!(
                    "NtQuerySystemInformation {status:#x}"
                )));
            }
            if used == 0 || used as usize > bytes {
                return Err(invalid(format!("class {kind}, {used} bytes")));
            }
            return Ok(used as usize);
        }
    }

    pub fn snapshot(&mut self) -> io::Result<Raw> {
        let n = self.read(SystemProcessorPerformanceInformation)?;
        if !n.is_multiple_of(size_of::<Cpu>()) {
            return Err(invalid(format!("core bytes {n}")));
        }
        let mut cores = Vec::with_capacity(n / size_of::<Cpu>());
        let start = self.storage.as_ptr().cast::<u8>();
        for off in (0..n).step_by(size_of::<Cpu>()) {
            // Fixed-size records, checked above. The unions contain 100 ns counts.
            unsafe {
                let c = start.add(off).cast::<Cpu>().read_unaligned();
                cores.push(Counters {
                    total: (*c.KernelTime.QuadPart() + *c.UserTime.QuadPart()) as u64,
                    idle: *c.IdleTime.QuadPart() as u64,
                });
            }
        }
        let at = Instant::now();
        let mut memory = MEMORYSTATUSEX {
            dwLength: size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        if unsafe { GlobalMemoryStatusEx(&mut memory) } == 0 {
            return Err(Error::last_os_error());
        }
        let used = self.read(SystemProcessInformation)?;
        let base = self.storage.as_ptr().cast::<u8>();
        let mut processes = Vec::with_capacity(640);
        let mut offset = 0;
        loop {
            let header = offset_of!(SYSTEM_PROCESS_INFORMATION, Threads);
            if used - offset < header {
                return Err(invalid(format!("process header {offset}/{used}")));
            }
            // Only the fixed header is needed. A process exiting may have no threads.
            let mut info: SYSTEM_PROCESS_INFORMATION = unsafe { std::mem::zeroed() };
            unsafe {
                std::ptr::copy_nonoverlapping(
                    base.add(offset),
                    (&raw mut info).cast::<u8>(),
                    header,
                );
            }
            let step = info.NextEntryOffset as usize;
            if step != 0 && (step < header || step > used - offset) {
                return Err(invalid(format!("stride {step} at {offset}/{used}")));
            }
            let pid = info.UniqueProcessId as usize as u32;
            if pid != 0 {
                let name = &info.ImageName;
                let len = name.Length as usize;
                let title = if len == 0 {
                    format!("PID {pid}")
                } else {
                    let ptr = name.Buffer as usize;
                    if ptr < base as usize
                        || ptr
                            .checked_add(len)
                            .is_none_or(|end| end > base as usize + used)
                        || !len.is_multiple_of(2)
                        || !ptr.is_multiple_of(2)
                    {
                        return Err(invalid(format!(
                            "name PID {pid} at {}+{len}/{used}",
                            ptr.wrapping_sub(base as usize)
                        )));
                    }
                    String::from_utf16_lossy(unsafe {
                        std::slice::from_raw_parts(name.Buffer, len / 2)
                    })
                };
                unsafe {
                    processes.push(Process {
                        id: Id {
                            pid,
                            started: *info.CreateTime.QuadPart() as u64,
                        },
                        parent: info.InheritedFromUniqueProcessId as usize as u32,
                        name: title,
                        session: info.SessionId,
                        cpu_time: (*info.KernelTime.QuadPart() + *info.UserTime.QuadPart()) as u64,
                        read: *info.ReadTransferCount.QuadPart() as u64,
                        written: *info.WriteTransferCount.QuadPart() as u64,
                        resident: info.WorkingSetSize as u64,
                        private: info.PrivatePageCount as u64,
                        handles: info.HandleCount,
                        threads: info.NumberOfThreads,
                        ..Default::default()
                    });
                }
            }
            if step == 0 {
                break;
            }
            offset += step;
        }
        Ok(Raw {
            at,
            cores,
            processes,
            physical: memory.ullTotalPhys,
            used: memory.ullTotalPhys.saturating_sub(memory.ullAvailPhys),
        })
    }
}

struct Handle(HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}

fn checked(id: Id, access: u32) -> io::Result<Handle> {
    let raw = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | access, 0, id.pid) };
    if raw.is_null() {
        return Err(Error::last_os_error());
    }
    let h = Handle(raw);
    let [mut start, mut end, mut kernel, mut user] = [FILETIME::default(); 4];
    if unsafe { GetProcessTimes(h.0, &mut start, &mut end, &mut kernel, &mut user) } == 0 {
        return Err(Error::last_os_error());
    }
    let created = u64::from(start.dwLowDateTime) | (u64::from(start.dwHighDateTime) << 32);
    if id.started != created {
        return Err(Error::other("PID reused"));
    }
    Ok(h)
}

pub fn path(id: Id) -> io::Result<std::path::PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    let h = checked(id, 0)?;
    let mut buf = vec![0u16; 32768];
    let mut n = buf.len() as u32;
    if unsafe { QueryFullProcessImageNameW(h.0, 0, buf.as_mut_ptr(), &mut n) } == 0 {
        return Err(Error::last_os_error());
    }
    Ok(std::ffi::OsString::from_wide(&buf[..n as usize]).into())
}

pub fn session() -> Option<u32> {
    let mut session = 0;
    (unsafe { ProcessIdToSessionId(std::process::id(), &mut session) } != 0).then_some(session)
}

pub fn permitted(id: Id, target_session: u32) -> bool {
    id.pid > 4
        && id.started != 0
        && id.pid != std::process::id()
        && target_session != 0
        && Some(target_session) == session()
}

struct Windows {
    pid: u32,
    sent: bool,
}
pub fn run_dialog() -> io::Result<()> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::UI::Controls::Dialogs::*;
    let mut buffer = vec![0u16; 32768];
    let filter: Vec<_> = "Program (*.exe)\0*.exe\0\0".encode_utf16().collect();
    let mut dialog = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        lpstrFile: buffer.as_mut_ptr(),
        nMaxFile: buffer.len() as u32,
        lpstrFilter: filter.as_ptr(),
        Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_DONTADDTORECENT,
        ..Default::default()
    };
    if unsafe { GetOpenFileNameW(&mut dialog) } != 0 {
        let len = buffer
            .iter()
            .position(|&x| x == 0)
            .ok_or_else(|| invalid("file path"))?;
        let path = std::path::PathBuf::from(std::ffi::OsString::from_wide(&buffer[..len]));
        if !path.is_absolute()
            || !path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
        {
            return Err(Error::other("Select an executable (.exe)"));
        }
        std::process::Command::new(path).spawn()?;
    }
    Ok(())
}

unsafe extern "system" fn close_window(hwnd: HWND, data: LPARAM) -> i32 {
    // EnumWindows calls us synchronously while the target process handle is held.
    let windows = unsafe { &mut *(data as *mut Windows) };
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == windows.pid
            && IsWindowVisible(hwnd) != 0
            && PostMessageW(hwnd, WM_CLOSE, 0, 0) != 0
        {
            windows.sent = true;
        }
    }
    1
}

pub fn end(id: Id, force: bool) -> io::Result<()> {
    let h = checked(id, if force { PROCESS_TERMINATE } else { 0 })?;
    let (mut target_session, mut critical) = (0, 1);
    unsafe {
        if ProcessIdToSessionId(id.pid, &mut target_session) == 0
            || IsProcessCritical(h.0, &mut critical) == 0
        {
            return Err(Error::last_os_error());
        }
    }
    if critical != 0 || !permitted(id, target_session) {
        return Err(Error::from(ErrorKind::PermissionDenied));
    }
    if force {
        if unsafe { TerminateProcess(h.0, 1) } == 0 {
            return Err(Error::last_os_error());
        }
    } else {
        let mut windows = Windows {
            pid: id.pid,
            sent: false,
        };
        unsafe {
            EnumWindows(Some(close_window), (&raw mut windows) as LPARAM);
        }
        if !windows.sent {
            return Err(Error::other("No accessible application window"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn times() -> (u64, u64) {
        let [mut idle, mut kernel, mut user] = [FILETIME::default(); 3];
        assert_ne!(
            unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) },
            0
        );
        let value = |t: FILETIME| u64::from(t.dwLowDateTime) | (u64::from(t.dwHighDateTime) << 32);
        (value(kernel) + value(user), value(idle))
    }

    #[test]
    fn total_matches_independent_windows_system_times() {
        let mut reader = Collector::default();
        let a = reader.snapshot().unwrap();
        if a.cores.len() > 64 {
            return;
        }
        let before = times();
        std::thread::sleep(Duration::from_secs(2));
        let b = reader.snapshot().unwrap();
        let after = times();
        let (total, idle) = (after.0 - before.0, after.1 - before.1);
        let reference = 100. * (1. - idle as f64 / total as f64);
        let first = crate::monitor::Snapshot::new(a, None);
        let measured = crate::monitor::Snapshot::new(b, Some(&first)).cpu.unwrap();
        println!("Kanshi {measured:.3}% / GetSystemTimes {reference:.3}%");
        assert!(
            (measured - reference).abs() < 2.,
            "two system reads diverged"
        );
    }

    #[test]
    fn disposable_child() {
        if std::env::var_os("KANSHI_TEST_CHILD").is_some() {
            std::thread::sleep(Duration::from_secs(10));
        }
    }

    #[test]
    #[ignore = "requires an interactive Windows session, targets only a spawned test binary"]
    fn guard_pid_reuse_before_ending_own_child() {
        use std::os::windows::process::CommandExt;
        let mut child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "platform::tests::disposable_child"])
            .env("KANSHI_TEST_CHILD", "1")
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .unwrap();
        let raw = Collector::default().snapshot().unwrap();
        let p = raw
            .processes
            .iter()
            .find(|p| p.id.pid == child.id())
            .unwrap();
        assert!(permitted(p.id, p.session));
        assert!(!permitted(p.id, 0));
        assert!(
            end(
                Id {
                    started: p.id.started + 1,
                    ..p.id
                },
                true
            )
            .is_err()
        );
        assert!(child.try_wait().unwrap().is_none());
        end(p.id, true).unwrap();
        assert_eq!(child.wait().unwrap().code(), Some(1));
    }
}
