//! How much of the disk the folder with the packs takes.

use std::collections::HashMap;
use std::fs;

use crate::Launcher;
use crate::download::worker;
use crate::error::Error;
use crate::moving::{Found, can_share, shared};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Usage {
    /// The packs' own files, with their worlds.
    pub packs: u64,
    /// What they run on: the game, their mods, Java. A file that a pack has in
    /// common with this counts only here.
    pub shared: u64,
    /// What [`Launcher::free_up`] would delete.
    pub spare: u64,
    /// What [`Launcher::empty_trash`] would delete.
    pub trash: u64,
    /// What is left on the disk.
    pub free: u64,
}

impl Launcher {
    /// Goes through all files, which takes a while. An error when nothing can
    /// be written there.
    pub async fn usage(&self) -> Result<Usage, Error> {
        let spare = self.to_free().await?.bytes;
        let (root, store) = (self.0.root.clone(), self.0.store.clone());
        worker(move || {
            let probe = root.join(format!(".moru-{}", std::process::id()));
            // Before the first pack there is no folder yet.
            fs::create_dir_all(&root)
                .and_then(|()| fs::write(&probe, b""))
                .map_err(|error| Error::file(&root, error))?;
            let _ = fs::remove_file(&probe);
            let free = fs4::available_space(&root).map_err(|error| Error::file(&root, error))?;
            let twice = match can_share(&root) {
                true => shared(&root, &store),
                false => HashMap::new(),
            };
            let bytes = |folder: &str| {
                let mut found = Found::default();
                // What goes away meanwhile takes no room.
                let _ = found.look(&root, folder.into());
                let own = found.files.iter();
                let own = own.filter(|(file, _)| !twice.contains_key(file));
                own.map(|(_, bytes)| bytes).sum()
            };
            Ok(Usage {
                packs: bytes("i"),
                shared: bytes("store"),
                spare,
                trash: bytes("trash"),
                free,
            })
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use crate::fake::game::{open, world_with};

    #[tokio::test]
    async fn a_pack_and_what_it_runs_on_are_counted_apart() {
        let world = open(world_with(crate::fake::game::JAVA, |_, _| {})).await;
        let launcher = &world.launcher;
        let before = launcher.usage().await.unwrap();
        assert!(before.free > 0);
        let store = launcher.store().file("ab12");
        crate::files::write(&store, &[0; 1000]).unwrap();
        crate::files::write(&launcher.root().join("i/pack/game/own.txt"), &[0; 10]).unwrap();
        let after = launcher.usage().await.unwrap();
        assert_eq!(after.shared - before.shared, 1000);
        assert_eq!(after.packs - before.packs, 10);
    }
}
