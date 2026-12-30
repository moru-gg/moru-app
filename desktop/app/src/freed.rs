//! Memory that moru has no use for any more, and that would stay with it.

pub use system::{give_back, let_large_go};

#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[allow(unsafe_code)]
mod system {
    /// How large something has to be for its memory to be the system's own, and to go back there with it.
    const LARGE: libc::c_int = 256 << 10;

    /// glibc keeps what was given back to it, for each thread on its own, as that will want as much again. moru unpacks a few
    /// dozen pictures on all its threads when it starts, and hardly any after that: what it had for them would stay with it
    /// for ever. To be called before there is a second thread.
    pub fn let_large_go() {
        // SAFETY: it takes two numbers, and nobody else is there to ask for memory meanwhile.
        unsafe { libc::mallopt(libc::M_MMAP_THRESHOLD, LARGE) };
    }

    /// The small pieces too, those of all threads.
    pub fn give_back() {
        // SAFETY: it only looks at what is free, and any thread may have it do that.
        unsafe { libc::malloc_trim(0) };
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod system {
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};

    /// Windows does so by itself.
    pub fn let_large_go() {}

    /// All of it is moru's as before, but nothing keeps a place in the computer's memory until moru comes back to it.
    pub fn give_back() {
        // SAFETY: the handle always stands for this process, and the two numbers mean as little as possible.
        unsafe { SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX) };
    }
}

#[cfg(not(any(windows, all(target_os = "linux", target_env = "gnu"))))]
mod system {
    pub fn let_large_go() {}

    pub fn give_back() {}
}

#[cfg(all(test, target_os = "linux", target_env = "gnu"))]
mod tests {
    use moru_frame::measure;

    #[test]
    fn what_is_free_goes_back_to_the_system() {
        let held = || measure::memory().unwrap().main >> 20;
        let piece = || std::hint::black_box(vec![1u8; 64 << 10]);
        let mut pieces: Vec<_> = (0..512).map(|_| piece()).collect();
        // With one that is still needed behind them glibc keeps them all.
        let last = pieces.pop();
        drop(pieces);
        let kept = held();
        super::give_back();
        assert!(held() + 16 < kept, "{} of {kept} MB", held());
        drop(last);
    }
}
