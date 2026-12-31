//! What the computer is, and how much of it is in use.

use std::{fmt, time::Instant};

/// Everything there has been since the start, in seconds and bytes.
#[derive(Clone, Copy)]
pub struct Counters {
    at: Instant,
    own: f64,
    all: f64,
    reads: u64,
    read: u64,
    writes: u64,
    written: u64,
}

/// Between two looks.
#[derive(Clone, Copy, Default)]
pub struct Load {
    /// Processors that worked for moru, and for everybody.
    own: f32,
    all: f32,
    reads: u32,
    read: f32,
    writes: u32,
    written: f32,
}

impl fmt::Display for Load {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "cpu {:.1}/{:.1}", self.own, self.all)?;
        if self.reads > 0 {
            write!(f, " 읽기 {} {:.1}MB", self.reads, self.read)?;
        }
        if self.writes > 0 {
            write!(f, " 쓰기 {} {:.1}MB", self.writes, self.written)?;
        }
        Ok(())
    }
}

impl Counters {
    pub fn now() -> Self {
        let mut counters = Self {
            at: Instant::now(),
            own: 0.,
            all: 0.,
            reads: 0,
            read: 0,
            writes: 0,
            written: 0,
        };
        system::count(&mut counters);
        counters
    }

    pub fn since(&self, before: &Self) -> Load {
        let passed = (self.at - before.at).as_secs_f64().max(0.001);
        let megabytes = |now: u64, then: u64| now.saturating_sub(then) as f32 / 1e6;
        let times = |now: u64, then: u64| now.saturating_sub(then) as u32;
        Load {
            own: ((self.own - before.own) / passed) as f32,
            all: ((self.all - before.all) / passed) as f32,
            reads: times(self.reads, before.reads),
            read: megabytes(self.read, before.read),
            writes: times(self.writes, before.writes),
            written: megabytes(self.written, before.written),
        }
    }
}

/// The system, the processor and the memory.
pub fn about() -> String {
    let threads = std::thread::available_parallelism().map_or(0, |threads| threads.get());
    format!(
        "{}\n프로세서: {} (스레드 {threads}개)\n메모리: {:.0}GB",
        system::name(),
        processor(),
        system::memory() as f64 / f64::from(1 << 30),
    )
}

#[cfg(target_arch = "x86_64")]
fn processor() -> String {
    use std::arch::x86_64::__cpuid;
    if __cpuid(0x8000_0000).eax < 0x8000_0004 {
        return "?".to_owned();
    }
    let bytes: Vec<u8> = (0x8000_0002..=0x8000_0004)
        .map(|leaf| __cpuid(leaf))
        .flat_map(|four| [four.eax, four.ebx, four.ecx, four.edx])
        .flat_map(u32::to_le_bytes)
        .take_while(|byte| *byte != 0)
        .collect();
    String::from_utf8_lossy(&bytes).trim().to_owned()
}

#[cfg(not(target_arch = "x86_64"))]
fn processor() -> String {
    std::env::consts::ARCH.to_owned()
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod system {
    use std::{os::windows::process::CommandExt as _, process::Command};

    use windows_sys::Win32::{
        Foundation::FILETIME,
        System::{
            SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
            Threading::{
                CREATE_NO_WINDOW, GetCurrentProcess, GetProcessIoCounters, GetProcessTimes,
                GetSystemTimes, IO_COUNTERS,
            },
        },
    };

    use super::Counters;

    fn seconds(time: FILETIME) -> f64 {
        let ticks = u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime);
        ticks as f64 / 1e7
    }

    pub fn count(counters: &mut Counters) {
        const NONE: FILETIME = FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        };
        let [mut started, mut ended, mut kernel, mut user, mut idle] = [NONE; 5];
        let mut files = IO_COUNTERS::default();
        // SAFETY: each can be written to, and the handle always stands for this process.
        unsafe {
            let this = GetCurrentProcess();
            GetProcessTimes(this, &mut started, &mut ended, &mut kernel, &mut user);
            counters.own = seconds(kernel) + seconds(user);
            GetSystemTimes(&mut idle, &mut kernel, &mut user);
            // The kernel's time has the idle one in it.
            counters.all = seconds(kernel) + seconds(user) - seconds(idle);
            GetProcessIoCounters(this, &mut files);
        }
        counters.reads = files.ReadOperationCount;
        counters.read = files.ReadTransferCount;
        counters.writes = files.WriteOperationCount;
        counters.written = files.WriteTransferCount;
    }

    pub fn memory() -> u64 {
        let mut memory = MEMORYSTATUSEX {
            dwLength: size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        // SAFETY: it can be written to, and says how long it is.
        unsafe { GlobalMemoryStatusEx(&mut memory) };
        memory.ullTotalPhys
    }

    pub fn name() -> String {
        let mut ask = Command::new("cmd");
        ask.args(["/C", "ver"]).creation_flags(CREATE_NO_WINDOW);
        let told = ask.output().map(|told| told.stdout).unwrap_or_default();
        String::from_utf8_lossy(&told).trim().to_owned()
    }
}

#[cfg(not(windows))]
mod system {
    use std::fs;

    use super::Counters;

    /// As Linux counts the time of processors.
    const TICKS: f64 = 100.;

    fn numbers(line: &str) -> Vec<u64> {
        let words = line.split_whitespace();
        words.filter_map(|word| word.parse().ok()).collect()
    }

    pub fn count(counters: &mut Counters) {
        let read = |file: &str| fs::read_to_string(file).unwrap_or_default();
        let own = read("/proc/self/stat");
        let own = own.rsplit(')').next().map(|rest| {
            let words: Vec<&str> = rest.split_whitespace().collect();
            let time = |ix: usize| words.get(ix).and_then(|word| word.parse().ok());
            (time(11).unwrap_or(0_u64) + time(12).unwrap_or(0)) as f64 / TICKS
        });
        counters.own = own.unwrap_or_default();
        let all = read("/proc/stat");
        if let [user, nice, system, _, _, irq, soft, ..] =
            numbers(all.lines().next().unwrap_or_default())[..]
        {
            counters.all = (user + nice + system + irq + soft) as f64 / TICKS;
        }
        for line in read("/proc/self/io").lines() {
            let number = numbers(line).first().copied().unwrap_or_default();
            match line.split(':').next() {
                Some("syscr") => counters.reads = number,
                Some("rchar") => counters.read = number,
                Some("syscw") => counters.writes = number,
                Some("wchar") => counters.written = number,
                _ => {}
            }
        }
    }

    pub fn memory() -> u64 {
        let text = fs::read_to_string("/proc/meminfo").unwrap_or_default();
        let total = text.lines().next().map(numbers);
        total.and_then(|total| total.first().copied()).unwrap_or(0) * 1024
    }

    pub fn name() -> String {
        std::env::consts::OS.to_owned()
    }
}
