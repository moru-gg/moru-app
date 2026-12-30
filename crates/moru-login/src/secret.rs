//! Where secret values live: the OS keychain in the product, a map in tests.
//!
//! Only tokens and keys go here. Who an account belongs to and when it was
//! used last is no secret, and lies in a file of whoever keeps the accounts.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// The keychain service every moru secret is filed under.
pub const KEYCHAIN_SERVICE: &str = if cfg!(feature = "preview") {
    "moru-preview"
} else {
    "moru"
};

/// Windows Credential Manager caps one credential at 2,560 bytes, and a
/// ChatGPT access token plus its refresh token is longer than that, so longer
/// secrets are split across numbered entries.
const CHUNK_BYTES: usize = 2_000;
const CHUNK_MARKER: &str = "moru-chunks:";

/// A store for secret strings keyed by name.
pub trait SecretBackend: Send + Sync {
    fn get(&self, name: &str) -> Result<Option<String>, String>;
    fn set(&self, name: &str, value: &str) -> Result<(), String>;
    /// Removing a name that is not there is not an error.
    fn delete(&self, name: &str) -> Result<(), String>;
}

/// The OS keychain: macOS Keychain, Windows Credential Manager, the Secret
/// Service on Linux.
#[derive(Clone, Copy, Debug, Default)]
pub struct KeyringBackend;

impl KeyringBackend {
    fn entry(name: &str) -> Result<keyring::Entry, String> {
        #[cfg(not(windows))]
        let entry = keyring::Entry::new(KEYCHAIN_SERVICE, name);
        #[cfg(windows)]
        let entry = on_this_computer(name);
        entry.map_err(keychain_error)
    }
}

/// Windows would take it along to every computer on which somebody with an
/// account of his company or school signs in.
#[cfg(windows)]
fn on_this_computer(name: &str) -> keyring::Result<keyring::Entry> {
    if keyring::Entry::store_status().is_err() {
        return Err(keyring::Error::NoDefaultStore);
    }
    let stays = HashMap::from([("persistence", "local")]);
    let inner = keyring_core::Entry::new_with_modifiers(KEYCHAIN_SERVICE, name, &stays)?;
    Ok(keyring::Entry { inner })
}

/// The keychain's own entries, each short enough for every OS.
trait Entries {
    fn read(&self, name: &str) -> Result<Option<String>, String>;
    fn write(&self, name: &str, value: &str) -> Result<(), String>;
    /// Removing a name that is not there is not an error.
    fn remove(&self, name: &str) -> Result<(), String>;
}

impl Entries for KeyringBackend {
    fn read(&self, name: &str) -> Result<Option<String>, String> {
        match Self::entry(name)?.get_secret() {
            Ok(bytes) => String::from_utf8(bytes)
                .map(Some)
                .map_err(|_| format!("the keychain entry `{name}` is not text")),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(error) => Err(keychain_error(error)),
        }
    }

    fn write(&self, name: &str, value: &str) -> Result<(), String> {
        Self::entry(name)?
            .set_secret(value.as_bytes())
            .map_err(keychain_error)
    }

    fn remove(&self, name: &str) -> Result<(), String> {
        match Self::entry(name)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(error) => Err(keychain_error(error)),
        }
    }
}

fn keychain_error(error: keyring::Error) -> String {
    match error {
        keyring::Error::NoDefaultStore => {
            "no OS keychain is available on this machine (on Linux moru needs a Secret Service such as GNOME Keyring or KWallet); set the provider's environment variable instead".into()
        }
        other => format!("keychain: {other}"),
    }
}

/// The numbered entries behind a long secret. Two sets of names take turns,
/// so a new value never writes over the parts of the one in use.
struct Parts {
    count: usize,
    second: bool,
}

const SECOND: &str = ":b";

impl Parts {
    /// The parts `head` points at; `None` for a value of its own.
    fn of(head: &str) -> Option<Result<Parts, std::num::ParseIntError>> {
        let count = head.strip_prefix(CHUNK_MARKER)?;
        let (count, second) = match count.strip_suffix(SECOND) {
            Some(count) => (count, true),
            None => (count, false),
        };
        Some(count.parse().map(|count| Parts { count, second }))
    }

    fn head(&self) -> String {
        let set = if self.second { SECOND } else { "" };
        format!("{CHUNK_MARKER}{}{set}", self.count)
    }

    fn name(&self, name: &str, index: usize) -> String {
        let set = if self.second { "b" } else { "" };
        format!("{name}#{set}{index}")
    }

    fn names<'a>(&'a self, name: &'a str) -> impl DoubleEndedIterator<Item = String> + 'a {
        (1..=self.count).map(move |index| self.name(name, index))
    }

    /// The last one goes first: what is left when that breaks off can still be
    /// counted from the first one on.
    fn remove(&self, keychain: &impl Entries, name: &str) -> Result<(), String> {
        let mut names = self.names(name).rev();
        names.try_for_each(|part| keychain.remove(&part))
    }
}

fn read_secret(keychain: &impl Entries, name: &str) -> Result<Option<String>, String> {
    let Some(head) = keychain.read(name)? else {
        return Ok(None);
    };
    let Some(parts) = Parts::of(&head) else {
        return Ok(Some(head));
    };
    let parts = parts.map_err(|_| format!("the keychain entry `{name}` is damaged"))?;
    let mut value = String::new();
    for part in parts.names(name) {
        match keychain.read(&part)? {
            Some(part) => value.push_str(&part),
            None => return Err(format!("the keychain entry `{name}` is incomplete")),
        }
    }
    Ok(Some(value))
}

/// The new value is whole before anything of the old one goes: a keychain that
/// fails half way still has the old one.
fn write_secret(keychain: &impl Entries, name: &str, value: &str) -> Result<(), String> {
    let old = keychain
        .read(name)?
        .and_then(|head| Parts::of(&head))
        .and_then(Result::ok);
    if value.len() <= CHUNK_BYTES && !value.starts_with(CHUNK_MARKER) {
        keychain.write(name, value)?;
    } else {
        let pieces = split_utf8(value, CHUNK_BYTES);
        let parts = Parts {
            count: pieces.len(),
            second: old.as_ref().is_some_and(|old| !old.second),
        };
        let mut each = parts.names(name).zip(pieces);
        let written = each.try_for_each(|(part, piece)| keychain.write(&part, piece));
        if let Err(error) = written.and_then(|()| keychain.write(name, &parts.head())) {
            let _ = parts.remove(keychain, name);
            return Err(error);
        }
    }
    if let Some(old) = old {
        // Nothing points at it any more. What stays goes with the secret.
        let _ = old.remove(keychain, name);
    }
    Ok(())
}

/// Parts that nothing points at go as well: moru may have been ended while it
/// wrote them.
fn delete_secret(keychain: &impl Entries, name: &str) -> Result<(), String> {
    for second in [false, true] {
        let mut parts = Parts { count: 0, second };
        while keychain.read(&parts.name(name, parts.count + 1))?.is_some() {
            parts.count += 1;
        }
        parts.remove(keychain, name)?;
    }
    keychain.remove(name)
}

impl SecretBackend for KeyringBackend {
    fn get(&self, name: &str) -> Result<Option<String>, String> {
        read_secret(self, name)
    }

    fn set(&self, name: &str, value: &str) -> Result<(), String> {
        write_secret(self, name, value)
    }

    fn delete(&self, name: &str) -> Result<(), String> {
        delete_secret(self, name)
    }
}

/// Splits on character boundaries into pieces of at most `limit` bytes.
fn split_utf8(value: &str, limit: usize) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut rest = value;
    while !rest.is_empty() {
        let mut end = rest.len().min(limit);
        while !rest.is_char_boundary(end) {
            end -= 1;
        }
        let (part, tail) = rest.split_at(end);
        parts.push(part);
        rest = tail;
    }
    parts
}

/// An in-memory store. Clones share the same map, so two stores built on one
/// `MemoryBackend` behave like two processes sharing a keychain.
#[derive(Clone, Default)]
pub struct MemoryBackend {
    entries: Arc<Mutex<HashMap<String, String>>>,
}

impl MemoryBackend {
    pub fn new() -> MemoryBackend {
        MemoryBackend::default()
    }

    /// Names currently stored, sorted (tests).
    pub fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.lock().keys().cloned().collect();
        names.sort();
        names
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, String>> {
        self.entries
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl SecretBackend for MemoryBackend {
    fn get(&self, name: &str) -> Result<Option<String>, String> {
        Ok(self.lock().get(name).cloned())
    }

    fn set(&self, name: &str, value: &str) -> Result<(), String> {
        self.lock().insert(name.to_owned(), value.to_owned());
        Ok(())
    }

    fn delete(&self, name: &str) -> Result<(), String> {
        self.lock().remove(name);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A keychain that takes `writes` more entries, and lets `removes` more go.
    struct Failing {
        entries: Mutex<HashMap<String, String>>,
        writes: Mutex<usize>,
        removes: Mutex<usize>,
    }

    impl Failing {
        fn with(entries: &[(&str, &str)]) -> Self {
            let entries = entries
                .iter()
                .map(|&(name, value)| (name.into(), value.into()));
            Self {
                entries: Mutex::new(entries.collect()),
                writes: Mutex::new(usize::MAX),
                removes: Mutex::new(usize::MAX),
            }
        }

        fn names(&self) -> Vec<String> {
            let mut names: Vec<_> = self.entries.lock().unwrap().keys().cloned().collect();
            names.sort();
            names
        }
    }

    impl Entries for Failing {
        fn read(&self, name: &str) -> Result<Option<String>, String> {
            Ok(self.entries.lock().unwrap().get(name).cloned())
        }

        fn write(&self, name: &str, value: &str) -> Result<(), String> {
            assert!(value.len() <= CHUNK_BYTES);
            let mut writes = self.writes.lock().unwrap();
            *writes = writes.checked_sub(1).ok_or("locked")?;
            self.entries
                .lock()
                .unwrap()
                .insert(name.into(), value.into());
            Ok(())
        }

        fn remove(&self, name: &str) -> Result<(), String> {
            let mut removes = self.removes.lock().unwrap();
            *removes = removes.checked_sub(1).ok_or("locked")?;
            self.entries.lock().unwrap().remove(name);
            Ok(())
        }
    }

    #[test]
    fn a_secret_that_cannot_be_replaced_stays_readable() {
        let long = |letter: &str| letter.repeat(5_000);
        for (old, new) in [
            (long("a"), long("b")),
            ("a".to_owned(), long("b")),
            (long("a"), "b".to_owned()),
        ] {
            for writes in 0..8 {
                let keychain = Failing::with(&[]);
                // Twice, so either set of names may be the one in use.
                for before in [&new, &old] {
                    write_secret(&keychain, "login", before).unwrap();
                }
                let before = keychain.names();
                *keychain.writes.lock().unwrap() = writes;
                let set = write_secret(&keychain, "login", &new);
                // Nobody would find the parts of one that wasn't finished.
                assert!(set.is_ok() || keychain.names() == before, "{writes}");
                let kept = read_secret(&keychain, "login").unwrap().unwrap();
                assert_eq!(kept, *if set.is_ok() { &new } else { &old }, "{writes}");
                *keychain.writes.lock().unwrap() = usize::MAX;
                write_secret(&keychain, "login", &new).unwrap();
                assert_eq!(read_secret(&keychain, "login").unwrap().unwrap(), new);
                delete_secret(&keychain, "login").unwrap();
                assert_eq!(read_secret(&keychain, "login").unwrap(), None);
            }
        }
    }

    #[test]
    fn a_secret_saved_by_an_earlier_version_is_read() {
        let parts = [
            ("login", "moru-chunks:2"),
            ("login#1", "abc"),
            ("login#2", "def"),
        ];
        let keychain = Failing::with(&parts);
        assert_eq!(read_secret(&keychain, "login").unwrap().unwrap(), "abcdef");
        delete_secret(&keychain, "login").unwrap();
        assert!(keychain.names().is_empty());
    }

    #[test]
    fn nothing_of_a_secret_outlives_its_deletion() {
        // moru was ended before it had written the last one, twice.
        let parts = ["login#1", "login#b1", "login#b2", "login#b3"];
        let keychain = Failing::with(&parts.map(|part| (part, "part")));
        // And each time the keychain is locked again after a moment.
        for left in (0..parts.len()).rev() {
            *keychain.removes.lock().unwrap() = 1;
            assert!(delete_secret(&keychain, "login").is_err());
            assert_eq!(keychain.names().len(), left);
        }
        *keychain.removes.lock().unwrap() = 1;
        delete_secret(&keychain, "login").unwrap();
    }

    #[test]
    fn splits_on_char_boundaries() {
        let value = "가".repeat(1_000);
        let parts = split_utf8(&value, 2_000);
        assert!(parts.iter().all(|part| part.len() <= 2_000));
        assert_eq!(parts.concat(), value);
        assert!(split_utf8("", 10).is_empty());
    }

    /// Writes to the keychain of whoever runs it, so it is only for a computer
    /// that is thrown away.
    #[test]
    #[ignore = "it needs the keychain of the computer"]
    fn the_computers_own_keychain_keeps_and_forgets() {
        let (keychain, name) = (KeyringBackend, "moru-test:round-trip");
        let long = "토큰".repeat(CHUNK_BYTES);
        for secret in ["short", long.as_str(), "short again"] {
            keychain.set(name, secret).unwrap();
            assert_eq!(keychain.get(name).unwrap().as_deref(), Some(secret));
        }
        #[cfg(windows)]
        {
            let known = KeyringBackend::entry(name).unwrap().inner.get_attributes();
            assert!(known.unwrap()["persistence"].eq_ignore_ascii_case("local"));
        }
        keychain.delete(name).unwrap();
        assert_eq!(keychain.get(name), Ok(None));
        keychain.delete(name).unwrap();
    }
}
