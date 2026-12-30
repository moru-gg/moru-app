//! How fast a list of files comes from one site, to try out how it is asked.
//!
//! ```text
//! fetch <files.json> <address> <folder>
//! ```
//!
//! The list is `{"files": [{"name", "size", "sha1"}]}`, and each file is at its name below the address.

use std::path::PathBuf;
use std::time::Instant;

use moru_launcher::CancellationToken;
use moru_launcher::download::{Checksum, Downloads, Fetch};
use serde::Deserialize;

#[derive(Deserialize)]
struct List {
    files: Vec<File>,
}

#[derive(Deserialize)]
struct File {
    name: String,
    size: u64,
    sha1: String,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut arguments = std::env::args().skip(1);
    let mut next = || {
        arguments
            .next()
            .ok_or("fetch <files.json> <address> <folder>")
    };
    let (list, address, folder) = (next()?, next()?, PathBuf::from(next()?));
    let list: List = serde_json::from_slice(&std::fs::read(list)?)?;
    let files = list.files.iter().map(|file| {
        let checksum = Checksum::parse(&file.sha1).ok_or("a bad checksum")?;
        let url = format!("{address}/{}", file.name);
        Ok(Fetch::new(url, folder.join(&file.name), checksum).size(file.size))
    });
    let files = files.collect::<Result<Vec<_>, &str>>()?;
    let downloads = Downloads::new("moru-gg/moru-app/tests (moru.gg)")?;
    let began = Instant::now();
    let cancel = CancellationToken::new();
    let done = downloads.get(files, &|_| {}, &cancel).await?;
    let took = began.elapsed().as_secs_f64();
    let megabytes = done.bytes as f64 / (1024. * 1024.);
    println!("{took:.2} s, {:.1} MB/s, {done:?}", megabytes / took);
    Ok(())
}
