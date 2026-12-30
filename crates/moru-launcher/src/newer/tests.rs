use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::json;

use super::*;
use crate::Config;
use crate::fake::{Reply, Site};
use crate::sites::Sites;

const KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDM2QkFBQjhERkU3NDRFNDMKUldSRFRuVCtqYXU2TnVVRW9GeERyc3V0QWsxaHZ6cC82dUs4bDNYeURpaE9EWHo1V3RWSnEvQlcK";
/// Made with the tool the releases are signed with. The first is for 3.0.1, the
/// second for 2.1.0, and the third is somebody else's for 3.0.1.
const OURS: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVSRFRuVCtqYXU2TnBQM0hxeWRDS1QxR21BcHowT1RMVlI2bkRzeWhaZ2lNbkxiSGRKNVc2SFhhVS9sVFE3VXdvOEVNQkdTcXBjS3l5MWJFWHZzVHVDWmhaNUZNL1c1RHdJPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk4MjcyNzczCWZpbGU6Ym9keQl2ZXJzaW9uOjMuMC4xCmYrRzhRWS9tUUREQWJiVmxtK0VieitJQzNBbHBHQmxLamZnYVZQcXNpQlk2ekpReUZJUWhyd0ZabmNBNVVvQXFiS0NLMGZQTElTSlJEOFpobSsyY0NRPT0K";
const OLDER: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVSRFRuVCtqYXU2TmhCZytJV29iN0Q4U0lMZlhtRDFXRmF2NVlsVE5FTkhMZjJnak1GMURMbytQbDhlYWNQNHg5SmZpeCtaQ1NGTjAzYy9BTk9UYkZWWkJTMklYRENGQWdVPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk4MjcyNzczCWZpbGU6Ym9keQl2ZXJzaW9uOjIuMS4wCkRpZElsQ2NkVVBna01DbHFvTWtKS0dpWUhWc2ozaWFHczlnL1IwRlJlaFpDcjdwNTZlMkovSVI1WFppbkVSTnpLQWRlampBRHM1MG9yT2xIdWRpYkFRPT0K";
const THEIRS: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVUb001ZXVWbHl1cUFpbzhlSFpQYUZiZkkwa0xQbW5iVUdMbmhZbVdnQmJVeW5SM2VrbC9qWUJScHA0NUhXb2lMSFNYZldYb2JUdUNDQXp0Zk16TGNrRllpeFVFV2V1dlEwPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk4MjcyNzc0CWZpbGU6Ym9keQl2ZXJzaW9uOjMuMC4xClZkdWZ2S1BuTnFiUC9rOFkvS3lZaXU4MjRwTk44VDlVT1kzNWpuaXJ0dzAzUFVTTTI0RDJPSEdHakk5ZmV6eXJxNk4wOCsvM0dGZGxzeTlZSVVwN0RBPT0K";

fn body() -> Vec<u8> {
    (0..300_000).map(|at| (at % 251) as u8).collect()
}

fn launcher(folder: &Path, os: Os) -> Launcher {
    let platform = Platform {
        os,
        arch: Arch::X64,
        windows: None,
    };
    let config = Config::new(folder, "moru-test");
    Launcher::with(config, platform, Sites::default()).unwrap()
}

/// Its file breaks off in the middle the first time.
async fn site(signature: &'static str) -> Site {
    let asked = AtomicUsize::new(0);
    Site::new(move |request| match request.path.as_str() {
        "/feed?current=3.0.1" => Reply::new(204, ""),
        "/feed?current=3.0.0" | "/feed?current=3.0.2" => {
            let host = request.header("host").unwrap();
            let url = format!("http://{host}/moru_3.0.1_x64-setup.exe");
            let build = json!({ "url": url, "signature": signature });
            let said = json!({
                "version": "3.0.1", "notes": "Quicker", "pub_date": "2027-01-01T00:00:00Z",
                "platforms": { "windows-x86_64": build },
            });
            Reply::ok(said.to_string())
        }
        "/moru_3.0.1_x64-setup.exe" => {
            let reply = Reply::file(request, &body());
            match asked.fetch_add(1, Ordering::Relaxed) {
                0 => reply.broken_after(200_000),
                _ => reply,
            }
        }
        _ => Reply::new(404, ""),
    })
    .await
}

fn feed(site: &Site) -> Feed {
    Feed {
        url: site.url("/feed?current="),
        key: KEY.into(),
    }
}

#[tokio::test]
async fn a_newer_one_is_heard_of_and_fetched_to_its_end() {
    let folder = tempfile::tempdir().unwrap();
    let site = site(OURS).await;
    let feed = feed(&site);
    let windows = launcher(folder.path(), Os::Windows);
    assert_eq!(windows.newer(&feed, "3.0.1").await.unwrap(), None);
    // The feed may be behind.
    assert_eq!(windows.newer(&feed, "3.0.2").await.unwrap(), None);
    let linux = launcher(folder.path(), Os::Linux);
    assert_eq!(linux.newer(&feed, "3.0.0").await.unwrap(), None);

    let newer = windows.newer(&feed, "3.0.0").await.unwrap().unwrap();
    assert_eq!((&*newer.version, &*newer.notes), ("3.0.1", "Quicker"));
    let before = folder.path().join("newer/moru_3.0.0_x64-setup.exe.part");
    files::write(&before, b"half of an older one").unwrap();
    let (cancel, silent) = (CancellationToken::new(), |_| {});
    let fetch = windows.fetch_newer(&feed, &newer, &silent, &cancel);
    let package = fetch.await.unwrap();
    assert_eq!(package.version, "3.0.1");
    assert_eq!(fs::read(&package.path).unwrap(), body());
    assert!(!before.exists());
    let parts = |request: &crate::fake::Request| request.from().is_some_and(|from| from > 0);
    assert!(site.asked().iter().any(parts), "it goes on where it broke");

    windows.forget_newer().await;
    assert!(!folder.path().join("newer").exists());
}

#[tokio::test]
async fn what_others_signed_or_what_is_old_never_takes_its_place() {
    for signature in [THEIRS, OLDER, "bm9uZQ==", ""] {
        let folder = tempfile::tempdir().unwrap();
        let site = site(signature).await;
        let feed = feed(&site);
        let launcher = launcher(folder.path(), Os::Windows);
        let newer = launcher.newer(&feed, "3.0.0").await.unwrap().unwrap();
        let (cancel, silent) = (CancellationToken::new(), |_| {});
        let fetched = launcher.fetch_newer(&feed, &newer, &silent, &cancel).await;
        assert!(
            matches!(fetched, Err(Error::WrongFile { .. })),
            "{fetched:?}"
        );
        assert_eq!(files::all_in(&folder.path().join("newer")), [""; 0]);
    }
}

#[cfg(unix)]
mod app {
    use super::*;

    fn lay(app: &Path, script: &str) {
        use std::os::unix::fs::PermissionsExt;
        let program = app.join("Contents/MacOS/moru2");
        files::write(&program, script.as_bytes()).unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        files::write(&app.join("Contents/Info.plist"), script.as_bytes()).unwrap();
    }

    fn package(folder: &Path, script: &str) -> Package {
        let app = folder.join("packed/moru 2.app");
        lay(&app, script);
        let path = folder.join("moru_3.0.1_aarch64.app.tar.gz");
        let out = fs::File::create(&path).unwrap();
        let out = flate2::write::GzEncoder::new(out, flate2::Compression::fast());
        let mut tar = tar::Builder::new(out);
        tar.append_dir_all("moru 2.app", &app).unwrap();
        tar.into_inner().unwrap().finish().unwrap();
        Package {
            version: "3.0.1".into(),
            path,
        }
    }

    #[tokio::test]
    async fn an_app_gives_way_to_one_that_runs_here_and_to_no_other() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        let app = folder.join("Applications/My moru.app");
        lay(&app, "the old one");
        let program = app.join("Contents/MacOS/moru2");
        let there = || fs::read_to_string(app.join("Contents/Info.plist")).unwrap();

        let falls = "#!/bin/sh\necho 'no screen' >&2\nexit 1\n";
        let refused = package(folder, falls).take_place(&program, &[]).await;
        let Err(Error::Installer { output, .. }) = refused else {
            panic!("{refused:?}");
        };
        assert_eq!(output, "no screen");
        assert_eq!(there(), "the old one");

        let runs = "#!/bin/sh\n[ \"$1\" = --check ]\n";
        let done = package(folder, runs).take_place(&program, &[]).await;
        let again = if cfg!(target_os = "macos") {
            &app
        } else {
            &program
        };
        assert_eq!(done.unwrap(), Then::Restart(again.clone()));
        assert_eq!(there(), runs);
        let names = fs::read_dir(app.parent().unwrap()).unwrap();
        assert_eq!(names.count(), 1, "nothing is left beside it");

        let loose = folder.join("moru2");
        let nowhere = package(folder, runs).take_place(&loose, &[]).await;
        assert!(matches!(nowhere, Err(Error::Unreadable { .. })));
    }
}
