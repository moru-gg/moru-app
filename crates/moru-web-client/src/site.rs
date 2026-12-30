//! Which site a program talks to.

use std::env;
use std::ffi::OsString;

use reqwest::Url;

use crate::{WebError, safe_url};

pub const MORU: &str = "https://moru.gg";

/// Said when a program is built, and only of what people get: it may upload to
/// moru.gg without being told so. No start of another one can end up there.
const UPLOADS_TO: Option<&str> = option_env!("MORU_UPLOADS_TO");

/// Where everything goes that a program looks up, asks for and shares:
/// moru.gg, or another one while something is tried out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Site {
    pub(crate) origin: Url,
    /// Nothing is put there.
    pub(crate) only_reads: bool,
}

impl Default for Site {
    /// moru.gg, to read there.
    fn default() -> Self {
        Self {
            only_reads: true,
            ..Self::moru()
        }
    }
}

impl Site {
    fn moru() -> Self {
        Self::at(MORU).expect("moru.gg is an origin")
    }

    /// `address` is an HTTPS origin, or a loopback HTTP(S) origin for local
    /// development.
    pub fn at(address: &str) -> Result<Self, WebError> {
        let origin = Url::parse(address)
            .ok()
            .filter(|url| safe_url(url) && url.path() == "/" && url.query().is_none())
            .ok_or(WebError::InvalidInput(
                "expected an HTTPS or loopback API origin",
            ))?;
        Ok(Self {
            origin,
            only_reads: false,
        })
    }

    /// The one that a program of `version` was built and started for.
    /// `MORU_SITE` names another one than moru.gg.
    pub fn told(version: &str) -> Self {
        let text = |of: OsString| of.to_string_lossy().into_owned();
        let told = env::vars_os().map(|(name, value)| (text(name), text(value)));
        let is_for_people = UPLOADS_TO == Some("moru.gg");
        Self::told_by(told, is_for_people, version.contains("-dev"))
    }

    /// One that is for people but no release yet is being tried out once any
    /// other of moru's own variables is set.
    fn told_by(
        told: impl IntoIterator<Item = (String, String)>,
        is_for_people: bool,
        is_no_release: bool,
    ) -> Self {
        let mut other = None;
        let mut is_tried = false;
        for (name, value) in told {
            match name.as_str() {
                "MORU_SITE" => other = Some(Self::at(&value)),
                name => is_tried |= name.starts_with("MORU_"),
            }
        }
        match other {
            // Whoever wrote something else there did not mean moru.gg.
            Some(site) => site.unwrap_or_default(),
            None if is_for_people && !(is_no_release && is_tried) => Self::moru(),
            None => Self::default(),
        }
    }

    pub fn origin(&self) -> &Url {
        &self.origin
    }

    pub fn address(&self) -> &str {
        self.origin.as_str().trim_end_matches('/')
    }

    pub fn is_moru(&self) -> bool {
        self.address() == MORU
    }

    /// Whether anything may be put there.
    pub fn takes_uploads(&self) -> bool {
        !self.only_reads
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::{AppReport, CancellationToken, GlossaryProposalBatch, ReportKind, WebClient};

    const LOCAL: &str = "http://127.0.0.1:5195";

    fn told(variables: &[(&str, &str)], is_for_people: bool, version: &str) -> (String, bool) {
        let told = variables
            .iter()
            .map(|&(name, value)| (name.to_owned(), value.to_owned()));
        let site = Site::told_by(told, is_for_people, version.contains("-dev"));
        (site.address().to_owned(), site.takes_uploads())
    }

    const VERSIONS: [&str; 3] = ["3.0.0-dev", "3.0.0-beta.1", "3.0.0"];

    #[test]
    fn a_build_that_is_for_nobody_uploads_only_where_it_is_told() {
        for version in VERSIONS {
            for started in [&[][..], &[("MORU_ROOT", "/tmp/try")]] {
                let missing = told(started, false, version);
                assert_eq!(missing, (MORU.to_owned(), false), "{version}");
                let named = [started, &[("MORU_SITE", LOCAL)]].concat();
                assert_eq!(told(&named, false, version), (LOCAL.to_owned(), true));
            }
        }
        // This very build, as it was made and started.
        if env::var_os("MORU_SITE").is_none() {
            let is_for_people = UPLOADS_TO == Some("moru.gg");
            assert_eq!(Site::told("3.0.0").takes_uploads(), is_for_people);
        }
    }

    #[test]
    fn what_people_get_uploads_to_moru() {
        for version in VERSIONS {
            let on_a_desk = told(&[("PATH", "/bin")], true, version);
            assert_eq!(on_a_desk, (MORU.to_owned(), true), "{version}");
            let named = told(&[("MORU_SITE", LOCAL)], true, version);
            assert_eq!(named, (LOCAL.to_owned(), true));
            for wrong in ["", "127.0.0.1:5195", "http://moru.example", "https://a.b/c"] {
                let site = told(&[("MORU_SITE", wrong)], true, version);
                assert_eq!(site, (MORU.to_owned(), false), "{wrong}");
            }
        }
        // Whoever has a release may keep his games elsewhere. What isn't one
        // yet is being tried out then.
        let elsewhere = [("MORU_ROOT", "D:/games")];
        assert!(told(&elsewhere, true, "3.0.0").1);
        assert!(!told(&elsewhere, true, "3.0.0-dev.3").1);
    }

    #[tokio::test]
    async fn nothing_leaves_for_a_site_that_is_only_read() {
        let site = Site {
            only_reads: true,
            ..Site::at("http://127.0.0.1:9").unwrap()
        };
        let web = WebClient::of(&site, "3.0.0-dev", None).unwrap();
        assert_eq!(web.slots(&[]).await.err(), Some(WebError::OnlyTried));
        let cancel = CancellationToken::new();
        let kind = ReportKind::Untranslatable;
        let report = AppReport::new(kind, "a".into(), Uuid::nil(), "3".into(), "b".into());
        let sent = web.send_report(&report, &cancel).await;
        assert_eq!(sent.err(), Some(WebError::OnlyTried));
        let terms = GlossaryProposalBatch {
            installation_id: Uuid::nil(),
            source_lang: None,
            target_lang: "ko_kr".into(),
            model: None,
            terms: Vec::new(),
        };
        let sent = web.submit_terms(&terms, &cancel).await;
        assert_eq!(sent.err(), Some(WebError::OnlyTried));
    }
}
