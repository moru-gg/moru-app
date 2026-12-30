//! How long the program has been running and how much memory it holds, from the system itself.

use std::{fmt, time::Duration};

/// Memory only this program holds, in bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Memory {
    /// In the computer's own memory: what the task manager shows.
    pub main: u64,
    /// On its graphics cards.
    pub graphics: u64,
}

impl fmt::Display for Memory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let megabytes = |bytes: u64| (bytes as f64 / f64::from(1 << 20)).round();
        write!(f, "{} MB", megabytes(self.main))?;
        if self.graphics > 0 {
            write!(f, " + {} MB of graphics memory", megabytes(self.graphics))?;
        }
        Ok(())
    }
}

/// How long ago this program was started.
pub fn age() -> Option<Duration> {
    system::age()
}

pub fn memory() -> Option<Memory> {
    system::memory()
}

#[cfg(target_os = "linux")]
mod system {
    use std::{fs, time::Duration};

    use super::Memory;

    pub fn age() -> Option<Duration> {
        // The 22nd field, counted after the name, which may have spaces in it. In hundredths of a second since the start.
        let stat = fs::read_to_string("/proc/self/stat").ok()?;
        let started: f64 = stat
            .rsplit_once(')')?
            .1
            .split_whitespace()
            .nth(19)?
            .parse()
            .ok()?;
        let up: f64 = fs::read_to_string("/proc/uptime")
            .ok()?
            .split_whitespace()
            .next()?
            .parse()
            .ok()?;
        Duration::try_from_secs_f64(up - started / 100.).ok()
    }

    pub fn memory() -> Option<Memory> {
        let smaps = fs::read_to_string("/proc/self/smaps_rollup").ok()?;
        let of = |name: &str| -> u64 {
            let line = smaps.lines().find_map(|line| line.strip_prefix(name));
            line.and_then(|line| line.split_whitespace().next()?.parse::<u64>().ok())
                .unwrap_or(0)
                << 10
        };
        Some(Memory {
            main: of("Private_Clean:") + of("Private_Dirty:"),
            graphics: 0,
        })
    }
}

#[cfg(target_os = "windows")]
#[allow(unsafe_code)]
mod system {
    use std::time::Duration;

    use windows::{
        Win32::{
            Foundation::FILETIME,
            Graphics::Dxgi::{
                CreateDXGIFactory1, DXGI_MEMORY_SEGMENT_GROUP_LOCAL,
                DXGI_MEMORY_SEGMENT_GROUP_NON_LOCAL, DXGI_QUERY_VIDEO_MEMORY_INFO, IDXGIAdapter3,
                IDXGIFactory1,
            },
            System::{
                ProcessStatus::{
                    GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX, PROCESS_MEMORY_COUNTERS_EX2,
                },
                SystemInformation::GetSystemTimePreciseAsFileTime,
                Threading::{GetCurrentProcess, GetProcessTimes},
            },
        },
        core::Interface,
    };

    use super::Memory;

    pub fn age() -> Option<Duration> {
        let ticks =
            |time: FILETIME| u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime);
        let mut times = [FILETIME::default(); 4];
        let [started, ended, kernel, user] = &mut times;
        // SAFETY: all four can be written to, and the handle always stands for this process.
        let now = unsafe {
            GetProcessTimes(GetCurrentProcess(), started, ended, kernel, user).ok()?;
            GetSystemTimePreciseAsFileTime()
        };
        // In tenths of a microsecond.
        Some(Duration::from_nanos(
            ticks(now).checked_sub(ticks(*started))? * 100,
        ))
    }

    pub fn memory() -> Option<Memory> {
        Some(Memory {
            main: main()?,
            graphics: graphics().unwrap_or(0),
        })
    }

    fn main() -> Option<u64> {
        // What the task manager shows is only told by newer systems. Others tell what is reserved, which is more.
        let mut counters = PROCESS_MEMORY_COUNTERS_EX2::default();
        let size = size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32;
        // SAFETY: the pointer goes to a structure of the size given; each version begins with the one before.
        let told =
            unsafe { GetProcessMemoryInfo(GetCurrentProcess(), (&raw mut counters).cast(), size) };
        if told.is_ok() && counters.PrivateWorkingSetSize > 0 {
            return Some(counters.PrivateWorkingSetSize as u64);
        }
        let mut counters = PROCESS_MEMORY_COUNTERS_EX::default();
        let size = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
        // SAFETY: as above.
        unsafe { GetProcessMemoryInfo(GetCurrentProcess(), (&raw mut counters).cast(), size) }
            .ok()?;
        Some(counters.PrivateUsage as u64)
    }

    fn graphics() -> Option<u64> {
        // SAFETY: plain calls on interfaces that are counted.
        let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1() }.ok()?;
        let mut used = 0;
        for ix in 0.. {
            // SAFETY: as above; it answers with an error after the last one.
            let Ok(adapter) = (unsafe { factory.EnumAdapters1(ix) }) else {
                break;
            };
            let Ok(adapter) = adapter.cast::<IDXGIAdapter3>() else {
                continue;
            };
            for group in [
                DXGI_MEMORY_SEGMENT_GROUP_LOCAL,
                DXGI_MEMORY_SEGMENT_GROUP_NON_LOCAL,
            ] {
                let mut info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
                // SAFETY: `info` can be written to.
                if unsafe { adapter.QueryVideoMemoryInfo(0, group, &mut info) }.is_ok() {
                    used += info.CurrentUsage;
                }
            }
        }
        Some(used)
    }
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
mod system {
    use std::time::Duration;

    use super::Memory;

    pub fn age() -> Option<Duration> {
        None
    }

    pub fn memory() -> Option<Memory> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_megabytes() {
        assert_eq!(
            Memory {
                main: 88 << 20,
                graphics: 0
            }
            .to_string(),
            "88 MB"
        );
        assert_eq!(
            Memory {
                main: 88 << 20,
                graphics: 41 << 20
            }
            .to_string(),
            "88 MB + 41 MB of graphics memory"
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn this_program_is_young_and_holds_something() {
        assert!(age().unwrap() < Duration::from_secs(600));
        let before = memory().unwrap().main;
        let held = std::hint::black_box(vec![1u8; 32 << 20]);
        assert!(memory().unwrap().main >= before + held.len() as u64 - (4 << 20));
    }
}
