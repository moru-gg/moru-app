//! How packs are started: what the person has said for all of them, and what
//! for one alone. Where he has said nothing, moru decides.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, PoisonError};

use serde::{Deserialize, Serialize};

use crate::Launcher;
use crate::instance::Instance;

/// What every pack goes by that has nothing of its own.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Defaults {
    /// None: as much as the mods of each need.
    pub memory_mb: Option<u32>,
    /// What Java takes right away.
    pub least_memory_mb: Option<u32>,
    /// The person's own Java, by the number a version of the game asks for.
    pub javas: BTreeMap<u32, PathBuf>,
    /// They go after those that a pack's maker gave.
    pub java_args: Vec<String>,
    pub window: Window,
    /// A command before every start, and one after the game has ended.
    pub before: String,
    pub after: String,
    /// What the game and both commands find in their environment.
    pub variables: BTreeMap<String, String>,
}

/// How the game's window opens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Window {
    /// As the game does it by itself.
    #[default]
    Plain,
    Size {
        width: u32,
        height: u32,
    },
    Full,
}

/// How one pack starts: its own ways, and the usual ones for the rest.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ways {
    pub memory_mb: Option<u32>,
    pub least_memory_mb: Option<u32>,
    pub java_args: Vec<String>,
    pub window: Window,
    pub before: String,
    pub after: String,
    pub variables: BTreeMap<String, String>,
}

impl Defaults {
    pub fn ways(&self, own: &Instance) -> Ways {
        // Both belong together: the usual least may be more than its own most.
        let (memory_mb, least_memory_mb) = match own.memory_mb {
            Some(_) => (own.memory_mb, own.least_memory_mb),
            None if own.memory_by_mods => (None, None),
            None => (self.memory_mb, self.least_memory_mb),
        };
        let command =
            |own: &Option<String>, usual: &String| own.as_ref().unwrap_or(usual).to_owned();
        Ways {
            memory_mb,
            least_memory_mb,
            java_args: match &own.own_java_args {
                Some(own) => own.clone(),
                None => self.java_args_for(own),
            },
            window: own.window.unwrap_or(self.window),
            before: command(&own.before, &self.before),
            after: command(&own.after, &self.after),
            variables: own.variables.as_ref().unwrap_or(&self.variables).clone(),
        }
    }

    /// The arguments of a pack that has none from the person.
    pub fn java_args_for(&self, pack: &Instance) -> Vec<String> {
        let given = pack.java_args.iter();
        given.chain(&self.java_args).cloned().collect()
    }
}

impl Launcher {
    pub fn defaults(&self) -> Arc<Defaults> {
        let now = self.0.defaults.read();
        now.unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// For every start from now on. Whoever says so keeps them, and gives
    /// them to the next launcher in its [`crate::Config`].
    pub fn set_defaults(&self, defaults: Defaults) {
        let now = self.0.defaults.write();
        *now.unwrap_or_else(PoisonError::into_inner) = Arc::new(defaults);
    }

    /// How a pack starts as things are.
    pub fn ways(&self, instance: &Instance) -> Ways {
        self.defaults().ways(instance)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::setup::Version;

    #[test]
    fn a_pack_goes_its_own_way_only_where_it_has_one() {
        let words = |all: &[&str]| {
            all.iter()
                .map(|word| (*word).to_owned())
                .collect::<Vec<_>>()
        };
        let defaults = Defaults {
            memory_mb: Some(12288),
            least_memory_mb: Some(8192),
            java_args: words(&["-Dall=1"]),
            window: Window::Full,
            before: "sync down".to_owned(),
            variables: BTreeMap::from([("A".to_owned(), "1".to_owned())]),
            ..Defaults::default()
        };
        let mut pack = Instance::new("Pack", &Version::vanilla("1.21.1")).unwrap();
        pack.java_args = words(&["-Dmaker=1"]);
        let ways = defaults.ways(&pack);
        assert_eq!(
            (ways.memory_mb, ways.least_memory_mb),
            (Some(12288), Some(8192))
        );
        assert_eq!(ways.java_args, ["-Dmaker=1", "-Dall=1"]);
        assert_eq!(
            (ways.window, ways.before.as_str()),
            (Window::Full, "sync down")
        );

        pack.memory_mb = Some(4096);
        pack.own_java_args = Some(Vec::new());
        pack.window = Some(Window::Plain);
        pack.before = Some(String::new());
        let ways = defaults.ways(&pack);
        assert_eq!((ways.memory_mb, ways.least_memory_mb), (Some(4096), None));
        assert!(ways.java_args.is_empty() && ways.before.is_empty());
        assert_eq!(ways.window, Window::Plain);
        assert_eq!(ways.variables, defaults.variables);

        (pack.memory_mb, pack.memory_by_mods) = (None, true);
        let ways = defaults.ways(&pack);
        assert_eq!((ways.memory_mb, ways.least_memory_mb), (None, None));
    }

    #[test]
    fn they_are_read_back_as_they_were_written() {
        let defaults = Defaults {
            javas: BTreeMap::from([(21, "/java/21/bin/java".into())]),
            window: Window::Size {
                width: 1600,
                height: 900,
            },
            ..Defaults::default()
        };
        let text = serde_json::to_string(&defaults).unwrap();
        assert_eq!(serde_json::from_str::<Defaults>(&text).unwrap(), defaults);
        let older: Defaults = serde_json::from_str("{}").unwrap();
        assert_eq!(older, Defaults::default());
    }
}
