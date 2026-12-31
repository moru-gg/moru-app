//! What the program writes down about itself: in a file, as a window has nowhere else to say it.

use std::fs::File;

use env_logger::{Builder, Target};
use log::LevelFilter;

pub fn init() {
    let mut log = Builder::new();
    log.filter_level(LevelFilter::Warn)
        .filter_module("moru", LevelFilter::Info)
        .parse_default_env()
        .format_timestamp_millis();
    if cfg!(not(debug_assertions))
        && let Some(file) = open()
    {
        log.target(Target::Pipe(Box::new(file)));
    }
    log.init();
    // A program without a console says it to nobody otherwise.
    std::panic::set_hook(Box::new(|panic| {
        log::error!("{panic}");
        if !crate::start::is_seen() {
            crate::tell::no_window(&panic.to_string());
        }
    }));
}

/// What was there is written on.
fn open() -> Option<File> {
    let files = moru_engine::log_files();
    // The clock leaves nothing beside itself.
    #[cfg(feature = "frames")]
    let files = files.skip(1);
    let mut files =
        files.filter_map(|place| File::options().create(true).append(true).open(place).ok());
    files.next()
}
