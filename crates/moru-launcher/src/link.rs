//! What moru.gg's buttons hand to the app: `moru://pack/modrinth/EGs3lC8D/…`.
//! Any page can have a link like that, so there is nothing in it but numbers
//! and names of a fixed form: no address of a file, and nothing to be done.

use std::fmt;

use crate::sites::Site;

const SCHEMES: [&str; 2] = ["moru://", "moru-preview://"];
/// Longer than any there is.
const MOST: usize = 200;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Link {
    Pack {
        site: Site,
        /// The site's id for it; Modrinth's may be the name in its address.
        project: String,
        /// What moru.gg calls the translation it was opened from.
        translation: Option<String>,
    },
    Map {
        /// Its name in the address of its page on moru.gg.
        map: String,
        translation: String,
    },
}

impl Link {
    /// None for whatever this moru does not know, be it wrong or new.
    pub fn parse(address: &str) -> Option<Self> {
        if address.len() > MOST {
            return None;
        }
        let rest = SCHEMES
            .iter()
            .find_map(|scheme| address.strip_prefix(scheme))?;
        let parts: Vec<&str> = rest.split('/').collect();
        match parts[..] {
            ["pack", site, project] => Self::pack(site, project, None),
            ["pack", site, project, translation] => Self::pack(site, project, Some(translation)),
            ["map", map, translation] => Some(Self::Map {
                map: name(map)?,
                translation: name(translation)?,
            }),
            _ => None,
        }
    }

    fn pack(site: &str, project: &str, translation: Option<&str>) -> Option<Self> {
        let (site, project) = match site {
            "modrinth" => (Site::Modrinth, name(project)?),
            "curseforge" => (Site::CurseForge, number(project)?),
            "ftb" => (Site::Ftb, number(project)?),
            _ => return None,
        };
        let translation = match translation {
            Some(translation) => Some(name(translation)?),
            None => None,
        };
        Some(Self::Pack {
            site,
            project,
            translation,
        })
    }

    pub fn translation(&self) -> Option<&str> {
        match self {
            Self::Pack { translation, .. } => translation.as_deref(),
            Self::Map { translation, .. } => Some(translation),
        }
    }
}

/// The address again, always in the same form.
impl fmt::Display for Link {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Pack {
                site,
                project,
                translation,
            } => {
                let site = match site {
                    Site::CurseForge => "curseforge",
                    Site::Ftb => "ftb",
                    Site::Modrinth | Site::File => "modrinth",
                };
                write!(f, "moru://pack/{site}/{project}")?;
                match translation {
                    Some(translation) => write!(f, "/{translation}"),
                    None => Ok(()),
                }
            }
            Self::Map { map, translation } => write!(f, "moru://map/{map}/{translation}"),
        }
    }
}

fn name(text: &str) -> Option<String> {
    let is_plain = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_');
    let fits = (1..=100).contains(&text.len()) && text.bytes().all(is_plain);
    fits.then(|| text.to_owned())
}

fn number(text: &str) -> Option<String> {
    let number: u32 = name(text)?.parse().ok()?;
    // `007` is another way to write a number that has one already.
    (number > 0 && number.to_string() == text).then(|| text.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "281701e7-e4f5-4881-8ae0-464e7fcfab3d";
    /// What those are called that moved over from the first moru.gg.
    const OLD: &str = "migrated_cm9x1k2ab0000l804f3hq7y2z";

    #[test]
    fn a_link_is_read_and_written_the_same() {
        for address in [
            "moru://pack/modrinth/EGs3lC8D".to_owned(),
            format!("moru://pack/modrinth/prominence-2-fabric/{ID}"),
            format!("moru://pack/curseforge/466901/{ID}"),
            format!("moru://pack/curseforge/936875/{OLD}"),
            format!("moru://pack/ftb/130/{ID}"),
            format!("moru://map/clock-strikes-midnight/{ID}"),
        ] {
            let link = Link::parse(&address).expect(&address);
            assert_eq!(link.to_string(), address);
        }
        let preview = format!("moru-preview://pack/ftb/130/{ID}");
        assert_eq!(
            Link::parse(&preview).unwrap().to_string(),
            format!("moru://pack/ftb/130/{ID}")
        );
    }

    #[test]
    fn nothing_else_is_a_link() {
        let long = format!("moru://pack/modrinth/{}", "a".repeat(200));
        for address in [
            "",
            "moru://",
            "moru://pack",
            "moru://pack/modrinth",
            "moru://pack/modrinth/",
            "moru://pack/modrinth/EGs3lC8D/",
            "moru://pack/modrinth/EGs3lC8D/one/two",
            "moru://pack/modrinth/EGs3lC8D/one.two",
            "moru://pack/modrinth/../../i",
            "moru://pack/modrinth/a%20b",
            "moru://pack/modrinth/a?file=https://example.com/x.zip",
            "moru://pack/modrinth/모루",
            "moru://pack/modrinth/a\" --play \"b",
            "moru://pack/curseforge/466901x",
            "moru://pack/curseforge/0466901",
            "moru://pack/curseforge/0",
            "moru://pack/curseforge/99999999999",
            "moru://pack/file/1",
            "moru://play/some-pack",
            "moru://map/clock-strikes-midnight",
            "https://moru.gg/ko/pack/1",
            &long,
        ] {
            assert_eq!(Link::parse(address), None, "{address}");
        }
    }
}
