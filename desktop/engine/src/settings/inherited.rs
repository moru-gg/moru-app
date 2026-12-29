use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

use super::Settings;

/// Import once; removing a folder here must not restore it at the next launch.
pub(super) fn folders(data: &Path, settings: &mut Settings) -> io::Result<bool> {
    if settings.inherited_folders {
        return Ok(false);
    }
    let bytes = match fs::read(data.join("launcher-roots.json")) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
    };
    let roots: BTreeMap<String, PathBuf> = serde_json::from_slice(&bytes)?;
    for (launcher, path) in roots {
        if matches!(
            launcher.as_str(),
            "curseforge" | "modrinth" | "prism" | "multimc"
        ) && !path.as_os_str().is_empty()
            && !settings.folders.contains(&path)
        {
            settings.folders.push(path);
        }
    }
    settings.inherited_folders = true;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Kept;

    #[test]
    fn the_old_launchers_are_discovered_and_a_removed_folder_stays_removed() {
        let root = tempfile::tempdir().unwrap();
        let data = root.path().join("translations");
        fs::create_dir_all(&data).unwrap();
        let original = r#"{
            "curseforge": "D:\\Games\\CurseForge\\Instances",
            "modrinth": "E:\\Modrinth\\profiles",
            "prism": "D:\\Games\\Prism\\instances",
            "multimc": "D:\\Games\\Prism\\instances"
        }"#;
        let file = data.join("launcher-roots.json");
        fs::write(&file, original).unwrap();
        let kept = Kept::read(root.path());
        assert_eq!(
            kept.now().folders,
            [
                PathBuf::from(r"D:\Games\CurseForge\Instances"),
                PathBuf::from(r"E:\Modrinth\profiles"),
                PathBuf::from(r"D:\Games\Prism\instances"),
            ]
        );
        assert_eq!(fs::read_to_string(&file).unwrap(), original);
        kept.change(|settings| {
            settings
                .folders
                .retain(|path| !path.to_string_lossy().contains("CurseForge"))
        });
        kept.write();
        let again = Kept::read(root.path());
        assert_eq!(
            again.now().folders,
            [
                PathBuf::from(r"E:\Modrinth\profiles"),
                PathBuf::from(r"D:\Games\Prism\instances")
            ]
        );
    }

    #[test]
    fn new_folders_stay_and_an_unreadable_old_file_can_be_fixed() {
        let data = tempfile::tempdir().unwrap();
        let mut settings = Settings {
            folders: vec![PathBuf::from("/new/packs")],
            ..Settings::default()
        };
        let file = data.path().join("launcher-roots.json");
        fs::write(&file, "{").unwrap();
        assert!(folders(data.path(), &mut settings).is_err());
        fs::write(&file, r#"{"prism":"/old/instances"}"#).unwrap();
        assert!(folders(data.path(), &mut settings).unwrap());
        assert_eq!(
            settings.folders,
            [PathBuf::from("/new/packs"), PathBuf::from("/old/instances")]
        );
    }
}
