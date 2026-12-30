//! Something on the person's desktop that starts one pack.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::Launcher;
use crate::download::worker;
use crate::error::Error;
use crate::files;
use crate::instance::Instance;
use crate::places::desktop_folder;
use crate::platform::Os;

/// Where their pictures are. It stays where it is when the packs move, as the
/// shortcuts do not hear of that.
pub(crate) const PICTURES: &str = "shortcuts";

/// What a shortcut starts, and how it looks.
#[derive(Clone, Debug)]
pub struct Shortcut {
    /// moru, and what it has to hear to start this pack.
    pub program: PathBuf,
    pub arguments: Vec<String>,
    /// A PNG of 256 by 256 pixels.
    pub picture: Option<Vec<u8>>,
}

impl Launcher {
    /// Puts a shortcut for a pack on the person's desktop, and says where it
    /// is.
    pub async fn make_shortcut(
        &self,
        instance: &Instance,
        shortcut: Shortcut,
    ) -> Result<PathBuf, Error> {
        let nowhere = || Error::unreadable("Desktop", "nobody knows where");
        let desktop = desktop_folder().ok_or_else(nowhere)?;
        let pictures = self.0.first.join(PICTURES);
        let (os, instance) = (self.0.platform.os, instance.clone());
        worker(move || {
            let path = shortcut.make(os, &instance, &desktop, &pictures)?;
            if os == Os::Linux {
                // GNOME opens it as a text until somebody says that it is
                // all right. Others do not know the word.
                let mut trust = Command::new("gio");
                trust
                    .arg("set")
                    .arg(&path)
                    .args(["metadata::trusted", "true"]);
                let _ = trust.stdout(Stdio::null()).stderr(Stdio::null()).status();
            }
            Ok(path)
        })
        .await
    }
}

impl Shortcut {
    fn make(
        &self,
        os: Os,
        instance: &Instance,
        desktop: &Path,
        pictures: &Path,
    ) -> Result<PathBuf, Error> {
        let name = plain(&instance.name);
        let picture = |kind: &str, bytes: fn(&[u8]) -> Vec<u8>| {
            let Some(png) = &self.picture else {
                return Ok(None);
            };
            let path = pictures.join(format!("{}.{kind}", instance.id));
            files::write(&path, &bytes(png)).map(|()| Some(path))
        };
        match os {
            Os::Windows => {
                let link = self.link(picture("ico", ico)?.as_deref());
                put(desktop, &name, "lnk", &link)
            }
            Os::Linux => {
                let entry = self.entry(&instance.name, picture("png", <[u8]>::to_vec)?);
                let path = put(desktop, &name, "desktop", entry.as_bytes())?;
                may_run(&path)?;
                Ok(path)
            }
            Os::Mac => {
                let app = free(desktop, &name, "app");
                let inside = app.join("Contents");
                if let Some(png) = &self.picture {
                    files::write(&inside.join("Resources/pack.icns"), &icns(png))?;
                }
                let program = inside.join("MacOS/start");
                files::write(&program, self.script().as_bytes())?;
                may_run(&program)?;
                let about = about(&instance.id, &instance.name);
                files::write(&inside.join("Info.plist"), about.as_bytes())?;
                Ok(app)
            }
        }
    }

    /// [Windows' own format](https://learn.microsoft.com/openspecs/windows_protocols/ms-shllink).
    fn link(&self, icon: Option<&Path>) -> Vec<u8> {
        const HAS_PLACE: u32 = 0x02;
        const HAS_FOLDER: u32 = 0x10;
        const HAS_ARGUMENTS: u32 = 0x20;
        const HAS_ICON: u32 = 0x40;
        const IS_UNICODE: u32 = 0x80;
        let program = self.program.to_string_lossy();
        let folder = self.program.parent().unwrap_or(Path::new(""));
        let arguments: Vec<String> = self.arguments.iter().map(|word| quoted(word)).collect();

        let mut link = Vec::new();
        let number = |link: &mut Vec<u8>, number: u32| link.extend(number.to_le_bytes());
        number(&mut link, 0x4c);
        link.extend([1, 0x14, 2, 0, 0, 0, 0, 0, 0xc0, 0, 0, 0, 0, 0, 0, 0x46]);
        let icon_flag = if icon.is_some() { HAS_ICON } else { 0 };
        let flags = HAS_PLACE | HAS_FOLDER | HAS_ARGUMENTS | icon_flag | IS_UNICODE;
        number(&mut link, flags);
        // An ordinary file, of which nobody noted the times and the size.
        number(&mut link, 0x20);
        link.extend([0; 24 + 4 + 4]);
        // In a window of its usual size.
        number(&mut link, 1);
        link.extend([0; 2 + 2 + 4 + 4]);

        // Where the program is: once for programs from before Unicode, which
        // have to do without its other letters.
        let old: Vec<u8> = program
            .chars()
            .map(|letter| {
                u8::try_from(letter)
                    .ok()
                    .filter(u8::is_ascii)
                    .unwrap_or(b'?')
            })
            .collect();
        let new: Vec<u8> = program.encode_utf16().flat_map(u16::to_le_bytes).collect();
        // The disk: seventeen bytes that say that it is one in the computer.
        let (header, disk) = (0x24, 17);
        let old_at = header + disk;
        let rest_at = old_at + old.len() as u32 + 1;
        let new_at = rest_at + 1;
        let new_rest_at = new_at + new.len() as u32 + 2;
        let size = new_rest_at + 2;
        for word in [
            size,
            header,
            1,
            header,
            old_at,
            0,
            rest_at,
            new_at,
            new_rest_at,
            disk,
            3,
            0,
            16,
        ] {
            number(&mut link, word);
        }
        link.push(0);
        link.extend(old);
        link.extend([0, 0]);
        link.extend(new);
        link.extend([0; 4]);

        let mut say = |text: &str| {
            let text: Vec<u16> = text.encode_utf16().collect();
            link.extend((text.len() as u16).to_le_bytes());
            link.extend(text.into_iter().flat_map(u16::to_le_bytes));
        };
        say(&folder.to_string_lossy());
        say(&arguments.join(" "));
        if let Some(icon) = icon {
            say(&icon.to_string_lossy());
        }
        // Nothing more follows.
        number(&mut link, 0);
        link
    }

    /// [What desktops on Linux read](https://specifications.freedesktop.org/desktop-entry-spec/latest/).
    fn entry(&self, name: &str, icon: Option<PathBuf>) -> String {
        let program = self.program.to_string_lossy();
        let words = std::iter::once(&*program).chain(self.arguments.iter().map(String::as_str));
        let words: Vec<String> = words
            .map(|word| {
                let mut said = String::from("\"");
                for letter in word.chars() {
                    match letter {
                        // Once for the command, once more for the file.
                        '\\' => said.push_str(r"\\\\"),
                        '"' | '`' | '$' => {
                            said.push_str(r"\\");
                            said.push(letter);
                        }
                        '%' => said.push_str("%%"),
                        letter => said.push(letter),
                    }
                }
                said + "\""
            })
            .collect();
        let name = name.replace('\\', "\\\\").replace(['\n', '\r'], " ");
        let icon = icon.map(|icon| format!("Icon={}\n", icon.display()));
        format!(
            "[Desktop Entry]\nType=Application\nName={name}\nExec={}\n{}Terminal=false\nCategories=Game;\n",
            words.join(" "),
            icon.unwrap_or_default(),
        )
    }

    fn script(&self) -> String {
        let program = self.program.to_string_lossy();
        let words = std::iter::once(&*program).chain(self.arguments.iter().map(String::as_str));
        let words: Vec<_> = words
            .map(|word| format!("'{}'", word.replace('\'', r"'\''")))
            .collect();
        format!("#!/bin/sh\nexec {}\n", words.join(" "))
    }
}

/// A name that every system takes for a file.
fn plain(name: &str) -> String {
    let is_bad = |letter: char| letter.is_control() || r#"<>:"/\|?*"#.contains(letter);
    let name = name.replace(is_bad, " ");
    let name = name.trim_matches(|letter: char| letter == '.' || letter.is_whitespace());
    if name.is_empty() {
        "moru".to_owned()
    } else {
        name.to_owned()
    }
}

fn quoted(word: &str) -> String {
    if word.contains(char::is_whitespace) {
        format!("\"{word}\"")
    } else {
        word.to_owned()
    }
}

fn free(folder: &Path, name: &str, kind: &str) -> PathBuf {
    let more = (2..).map(|count| format!("{name} ({count}).{kind}"));
    let mut all = std::iter::once(format!("{name}.{kind}")).chain(more);
    let name = all.find(|name| folder.join(name).symlink_metadata().is_err());
    folder.join(name.expect("there are more numbers than files"))
}

/// Who asks twice has one.
fn put(folder: &Path, name: &str, kind: &str, bytes: &[u8]) -> Result<PathBuf, Error> {
    let usual = folder.join(format!("{name}.{kind}"));
    if fs::read(&usual).is_ok_and(|there| there == bytes) {
        return Ok(usual);
    }
    let path = free(folder, name, kind);
    files::write(&path, bytes).map(|()| path)
}

#[cfg(unix)]
fn may_run(path: &Path) -> Result<(), Error> {
    use std::os::unix::fs::PermissionsExt;
    let mode = fs::Permissions::from_mode(0o755);
    fs::set_permissions(path, mode).map_err(|error| Error::file(path, error))
}

#[cfg(not(unix))]
fn may_run(_: &Path) -> Result<(), Error> {
    Ok(())
}

/// A PNG as an icon for Windows: a list of one picture before it.
fn ico(png: &[u8]) -> Vec<u8> {
    // One icon, of 256 pixels, which is written as 0, in 32 bits a pixel.
    let mut icon = vec![0, 0, 1, 0, 1, 0, 0, 0, 0, 0, 1, 0, 32, 0];
    icon.extend((png.len() as u32).to_le_bytes());
    icon.extend(22_u32.to_le_bytes());
    icon.extend(png);
    icon
}

/// The same for macOS.
fn icns(png: &[u8]) -> Vec<u8> {
    let size = png.len() as u32 + 8;
    let mut icon = b"icns".to_vec();
    icon.extend((size + 8).to_be_bytes());
    icon.extend(b"ic08");
    icon.extend(size.to_be_bytes());
    icon.extend(png);
    icon
}

fn about(id: &str, name: &str) -> String {
    let name = name.replace('&', "&amp;").replace('<', "&lt;");
    let entries = [
        ("CFBundleExecutable", "start"),
        ("CFBundleIconFile", "pack"),
        ("CFBundleIdentifier", &format!("gg.moru.pack.{id}")),
        ("CFBundleName", &name),
        ("CFBundlePackageType", "APPL"),
    ];
    let entries: String = entries
        .iter()
        .map(|(key, value)| format!("  <key>{key}</key><string>{value}</string>\n"))
        .collect();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\"><dict>\n{entries}</dict></plist>\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::setup::Version;

    fn shortcut(program: &str) -> Shortcut {
        Shortcut {
            program: program.into(),
            arguments: vec!["--play".to_owned(), "pack-ab12".to_owned()],
            picture: Some(b"a png".to_vec()),
        }
    }

    #[test]
    fn a_link_for_windows_says_where_the_program_is() {
        let own = shortcut(r"C:\Users\홍길동\AppData\Local\moru\moru.exe");
        // The way the program is written is Windows', so its folder is only
        // found there.
        let link = own.link(Some(Path::new(r"D:\moru\shortcuts\pack.ico")));
        let number = |at: usize| u32::from_le_bytes(link[at..at + 4].try_into().unwrap()) as usize;
        assert_eq!(number(0), 0x4c);
        let place = 0x4c;
        let from = place + number(place + 28);
        let words = |from: usize, count: usize| {
            let (units, _) = link[from..from + count * 2].as_chunks();
            let units: Vec<u16> = units.iter().copied().map(u16::from_le_bytes).collect();
            String::from_utf16(&units).unwrap()
        };
        let program = own.program.to_str().unwrap();
        assert_eq!(words(from, program.encode_utf16().count()), program);
        let old = place + number(place + 16);
        assert!(link[old..].starts_with(b"C:\\Users\\???\\AppData"));
        // Then come the folder, the arguments and the icon, each with its
        // length before it, and four bytes that say that this is all.
        let mut at = place + number(place);
        let mut said = Vec::new();
        for _ in 0..3 {
            let count = usize::from(u16::from_le_bytes([link[at], link[at + 1]]));
            said.push(words(at + 2, count));
            at += 2 + count * 2;
        }
        assert_eq!(
            said[1..],
            ["--play pack-ab12", r"D:\moru\shortcuts\pack.ico"]
        );
        assert_eq!(link.len(), at + 4);
    }

    #[test]
    fn each_desktop_gets_its_own_kind_of_shortcut() {
        let folder = tempfile::tempdir().unwrap();
        let (desktop, pictures) = (
            folder.path().join("desktop"),
            folder.path().join("pictures"),
        );
        let pack = Instance::new("My: Pack 100%", &Version::vanilla("1.21.1")).unwrap();
        let own = shortcut("/opt/my moru/$moru");
        let make = |os: Os| own.make(os, &pack, &desktop, &pictures).unwrap();
        let entry = make(Os::Linux);
        assert_eq!(entry, desktop.join("My  Pack 100%.desktop"));
        let said = fs::read_to_string(&entry).unwrap();
        assert!(said.contains("\nName=My: Pack 100%\n"));
        assert!(said.contains("\nExec=\"/opt/my moru/\\\\$moru\" \"--play\" \"pack-ab12\"\n"));
        // Asked for again it is the same one; another pack's name is taken.
        assert_eq!(make(Os::Linux), entry);
        files::write(&entry, b"another").unwrap();
        assert_eq!(make(Os::Linux), desktop.join("My  Pack 100% (2).desktop"));

        let app = make(Os::Mac);
        let script = fs::read_to_string(app.join("Contents/MacOS/start")).unwrap();
        assert_eq!(
            script,
            "#!/bin/sh\nexec '/opt/my moru/$moru' '--play' 'pack-ab12'\n"
        );
        let icon = fs::read(app.join("Contents/Resources/pack.icns")).unwrap();
        assert_eq!(icon.len(), 16 + 5);

        assert!(make(Os::Windows).ends_with("My  Pack 100%.lnk"));
        let icon = fs::read(pictures.join(format!("{}.ico", pack.id))).unwrap();
        assert_eq!(&icon[22..], b"a png");
    }
}
