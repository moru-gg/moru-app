//! Whether a pack somebody has in a file is another version of one that is
//! here. A site that has the very same file says so; else it goes by the name
//! and by the mods, most of which stay from one version to the next.

use std::collections::BTreeSet;

use crate::base::Base;
use crate::download::worker;
use crate::error::Error;
use crate::instance::Instance;
use crate::pack::{Pack, Pieces, is_mod, stem};
use crate::sites::Site;
use crate::{CancellationToken, Launcher};

/// Fewer than this could be the same in any two packs.
const FEW: usize = 10;

/// What a pack out of a file is to one that is here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kin {
    /// The version that is here.
    Same,
    /// Another version of it.
    Version,
    Other,
}

impl Launcher {
    /// What `pack` is to a pack that is here. If it is a version of it, it is
    /// noted as one, so that newer ones are found later.
    pub async fn kin(
        &self,
        instance: &Instance,
        pack: &mut Pack,
        cancel: &CancellationToken,
    ) -> Result<Kin, Error> {
        if pack.source.project.is_none() {
            self.recognize(pack, cancel).await;
        }
        let home = self.home(&instance.id)?;
        let base = worker(move || Base::read(&home)).await?;
        let Some(own) = &instance.source else {
            return Ok(Kin::Other);
        };
        let is_of_same_site = pack.source.project.is_some() && pack.source.site == own.site;
        let is_kin = if is_of_same_site && own.project.is_some() {
            pack.source.project == own.project
        } else {
            let names = [&own.name, &pack.source.name].map(|name| plain(name));
            alike(
                &names[0],
                &names[1],
                &mods(&base.pieces),
                &mods(&pack.pieces),
            )
        };
        if !is_kin {
            return Ok(Kin::Other);
        }
        if pack.source.project.is_none() && own.project.is_some() {
            pack.source.site = own.site;
            pack.source.project.clone_from(&own.project);
            pack.source.name.clone_from(&own.name);
            self.find_version(pack, cancel).await?;
        }
        let sums = |pieces: &Pieces| -> BTreeSet<(String, String)> {
            let all = pieces.iter();
            all.map(|(name, piece)| (name.clone(), piece.sha1.clone()))
                .collect()
        };
        let is_same = pack.source.version.is_some() && pack.source.version == own.version
            || !base.is_partial && sums(&base.pieces) == sums(&pack.pieces);
        Ok(if is_same { Kin::Same } else { Kin::Version })
    }

    /// Which of the project's versions a pack is, by what its maker called it.
    async fn find_version(&self, pack: &mut Pack, cancel: &CancellationToken) -> Result<(), Error> {
        let source = &mut pack.source;
        let Some(project) = source.project.clone().filter(|_| source.site != Site::File) else {
            return Ok(());
        };
        let releases = match self.releases(source.site, &project, cancel).await {
            Ok(releases) => releases,
            Err(Error::Cancelled) => return Err(Error::Cancelled),
            // Without the network it is a version nobody knows the number of.
            Err(_) => return Ok(()),
        };
        let own = number(&source.version_name);
        let found = releases.into_iter().find(|release| {
            !own.is_empty()
                && number(&release.name) == own
                && (release.games.is_empty() || release.games.contains(&pack.version.game))
        });
        if let Some(release) = found {
            source.version = release.item.version;
            source.version_name = release.name;
        }
        Ok(())
    }
}

/// `v4.3.0` and `4.3.0` are one, and so is `Pack-4.3.0.zip`.
fn number(name: &str) -> &str {
    let from = name.find(|letter: char| letter.is_ascii_digit());
    let name = name.strip_suffix(".zip").unwrap_or(name);
    from.and_then(|from| name.get(from..))
        .unwrap_or_default()
        .trim()
}

/// Letters and digits of a pack's name, without its version.
fn plain(name: &str) -> String {
    let is_version = |word: &str| {
        let word = word.trim_start_matches(['v', 'V']);
        word.contains('.') && word.starts_with(|letter: char| letter.is_ascii_digit())
    };
    let words = name.split_whitespace().filter(|word| !is_version(word));
    let letters = words
        .flat_map(str::chars)
        .filter(|letter| letter.is_alphanumeric());
    letters.flat_map(char::to_lowercase).collect()
}

fn mods(pieces: &Pieces) -> BTreeSet<String> {
    let mods = pieces.keys().filter(|name| is_mod(name));
    mods.map(|name| stem(name.rsplit('/').next().unwrap_or(name)))
        .collect()
}

fn alike(name: &str, other: &str, mods: &BTreeSet<String>, others: &BTreeSet<String>) -> bool {
    let is_named_so = !name.is_empty() && !other.is_empty() && {
        let (short, long) = if name.len() < other.len() {
            (name, other)
        } else {
            (other, name)
        };
        short == long || short.chars().count() > 5 && long.starts_with(short)
    };
    let few = mods.len().min(others.len());
    let common = mods.intersection(others).count();
    // Another pack by the same maker has a name like it, and other mods.
    if few < FEW {
        is_named_so
    } else {
        is_named_so && common * 2 >= few || common * 10 >= few * 9
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pack_is_told_by_its_name_and_its_mods() {
        assert_eq!(
            plain("Prominence II: Hasturian Era v4.3.0"),
            "prominenceiihasturianera"
        );
        assert_eq!(plain("All the Mods 10"), "allthemods10");
        assert_eq!(
            (number("v4.3.0"), number("Pack-1.2.zip"), number("beta")),
            ("4.3.0", "1.2", "")
        );
        let mods = |from: usize, to: usize| (from..to).map(|n| format!("mod{n}")).collect();
        let hundred: BTreeSet<String> = mods(0, 100);
        // Ten new ones, five gone.
        assert!(!alike("cool", "coolpack", &hundred, &mods(20, 110)));
        assert!(alike("coolpack", "coolpack", &hundred, &mods(5, 110)));
        assert!(alike("coolpack", "coolpackrpg", &hundred, &mods(5, 110)));
        // Called otherwise in the file, and all but the same.
        assert!(alike("coolpack", "export", &hundred, &mods(5, 110)));
        // The maker's next pack.
        assert!(!alike("coolpack", "coolpack2", &hundred, &mods(70, 200)));
        assert!(!alike("coolpack", "other", &hundred, &mods(70, 200)));
        assert!(alike("small", "small", &mods(0, 2), &mods(1, 4)));
    }
}
