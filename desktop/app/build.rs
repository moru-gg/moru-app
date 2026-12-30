//! Packs the pictures of the sample data into the program when `MORU_PACK_ART` names the folder they are in. They are
//! other people's, so they aren't in this repository; a program without them reads the folder `MORU_SAMPLE_ART`.

use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
};

fn main() {
    if env::var_os("CARGO_CFG_WINDOWS").is_some() {
        name_it();
    }
    println!("cargo::rerun-if-changed=build.rs");
    if env::var_os("CARGO_FEATURE_SAMPLE").is_some() {
        pack();
    }
}

fn pack() {
    println!("cargo::rerun-if-env-changed=MORU_PACK_ART");
    let mut files = Vec::new();
    if let Some(root) = env::var_os("MORU_PACK_ART")
        .filter(|root| !root.is_empty())
        .map(PathBuf::from)
    {
        println!("cargo::rerun-if-changed={}", root.display());
        collect(&root, &root, &mut files);
        files.sort();
    }
    // The number of files; for each its name and size; then all of them one after the other.
    let mut pack = Vec::from((files.len() as u32).to_le_bytes());
    let contents: Vec<_> = files
        .iter()
        .map(|(_, path)| fs::read(path).expect("the picture can be read"))
        .collect();
    for ((name, _), content) in files.iter().zip(&contents) {
        pack.extend((name.len() as u32).to_le_bytes());
        pack.extend(name.as_bytes());
        pack.extend((content.len() as u32).to_le_bytes());
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("cargo names OUT_DIR")).join("art.pack");
    let mut file = fs::File::create(out).expect("the pack can be made");
    file.write_all(&pack).expect("the pack can be written");
    for content in contents {
        file.write_all(&content).expect("the pack can be written");
    }
}

/// Windows shows the icon and the name that are in a program's file. The window takes the icon with the number 1.
fn name_it() {
    let version = env::var("CARGO_PKG_VERSION").expect("cargo names the version");
    let numbers = version.split('-').next().unwrap_or_default();
    let numbers = format!("{},0", numbers.replace('.', ","));
    let icons = Path::new("../../app/src-tauri/icons").canonicalize();
    let icon = icons.expect("the icons are there").join("icon.ico");
    let icon = icon.display().to_string();
    println!("cargo::rerun-if-changed={icon}");
    let (name, file) = match env::var_os("CARGO_FEATURE_PREVIEW") {
        Some(_) => ("moru 3 preview", "moru3-preview.exe"),
        None => ("moru", "moru2.exe"),
    };
    let text = format!(
        r#"1 ICON "{icon}"
1 VERSIONINFO
FILEVERSION {numbers}
PRODUCTVERSION {numbers}
FILEOS 0x40004L
FILETYPE 0x1L
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "FileDescription", "{name}"
      VALUE "FileVersion", "{version}"
      VALUE "OriginalFilename", "{file}"
      VALUE "ProductName", "{name}"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#,
        icon = icon.replace('\\', "\\\\"),
    );
    let file = PathBuf::from(env::var_os("OUT_DIR").expect("cargo names OUT_DIR")).join("moru.rc");
    fs::write(&file, text).expect("it can be written");
    let compiled = embed_resource::compile(&file, embed_resource::NONE);
    compiled
        .manifest_required()
        .expect("there is a resource compiler");
}

fn collect(root: &Path, folder: &Path, files: &mut Vec<(String, PathBuf)>) {
    for entry in fs::read_dir(folder)
        .expect("the folder can be read")
        .flatten()
    {
        let path = entry.path();
        if path.is_dir() {
            collect(root, &path, files);
        } else {
            let name = path
                .strip_prefix(root)
                .expect("it is in the folder")
                .to_string_lossy()
                .replace('\\', "/");
            files.push((name, path));
        }
    }
}
