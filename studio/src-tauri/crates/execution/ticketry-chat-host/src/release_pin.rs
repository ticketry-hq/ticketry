//! The one pinned T3 release, read from `config/t3-pin.json`.
//!
//! The JSON file is the only copy of every pin value: the version, commits,
//! protocol and migration that [`crate::T3_PIN`] checks against a running
//! server, the release asset the installer downloads and verifies, and the
//! unpacked tree every launch re-checks. It is parsed and validated once; a
//! malformed file fails this module's unit test, never a person's launch.

use std::fmt;
use std::net::IpAddr;
use std::sync::LazyLock;

use reqwest::Url;
use serde::Deserialize;

const PIN_FILE: &str = "config/t3-pin.json";
const PIN_TEXT: &str = include_str!("../../../../../../config/t3-pin.json");

/// Replaces the release URL's base (everything before the asset name).
/// Size and sha256 are still enforced, so it cannot install other bytes.
pub(crate) const RELEASE_BASE_URL_VARIABLE: &str = "TICKETRY_T3_RELEASE_BASE_URL";

/// The pinned T3 release.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct T3ReleasePin {
    pub schema: u32,
    pub version: String,
    pub commit: String,
    pub provenance_commit: String,
    pub protocol: u32,
    pub migration: u32,
    pub platform: String,
    pub asset: ReleaseAsset,
    pub tree: ReleaseTree,
    pub(crate) signing: ReleaseSigning,
}

/// The release archive: where it is published, its size and its sha256.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReleaseAsset {
    pub name: String,
    pub url: String,
    pub bytes: u64,
    pub sha256: String,
}

/// The unpacked tree below the archive's single root folder.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReleaseTree {
    pub root: String,
    pub files: u64,
    pub directories: u64,
    pub bytes: u64,
    pub digest: String,
    pub executable: String,
    pub executable_sha256: String,
}

/// Signing facts recorded for the pin-upgrade script; never checked at run time.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ReleaseSigning {
    pub(crate) team_id: String,
}

/// Why a pin or a release URL was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PinError {
    Parse(String),
    Invalid(&'static str),
    BaseUrl(String),
}

impl fmt::Display for PinError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Parse(error) => write!(f, "{PIN_FILE} does not parse: {error}"),
            Self::Invalid(field) => write!(f, "{PIN_FILE} has an invalid {field}"),
            Self::BaseUrl(reason) => write!(f, "{RELEASE_BASE_URL_VARIABLE} refused: {reason}"),
        }
    }
}

static RELEASE_PIN: LazyLock<T3ReleasePin> = LazyLock::new(|| {
    T3ReleasePin::parse(PIN_TEXT).unwrap_or_else(|error| panic!("{error}"))
});

/// The release this build installs, supervises and checks.
pub fn t3_release_pin() -> &'static T3ReleasePin {
    &RELEASE_PIN
}

impl T3ReleasePin {
    pub(crate) fn parse(text: &str) -> Result<Self, PinError> {
        let pin: Self = serde_json::from_str(text).map_err(|e| PinError::Parse(e.to_string()))?;
        pin.validate()?;
        Ok(pin)
    }

    fn validate(&self) -> Result<(), PinError> {
        let require = |ok: bool, field| if ok { Ok(()) } else { Err(PinError::Invalid(field)) };
        require(self.schema == 1, "schema")?;
        require(!self.version.is_empty() && !self.version.contains('/'), "version")?;
        require(is_hex(&self.commit, 7..=40), "commit")?;
        require(is_hex(&self.provenance_commit, 40..=40), "provenanceCommit")?;
        require(self.protocol > 0, "protocol")?;
        require(self.migration > 0, "migration")?;
        require(is_single_component(&self.asset.name), "asset.name")?;
        require(self.asset.url.ends_with(&format!("/{}", self.asset.name)), "asset.url")?;
        require(self.asset.url.starts_with("https://"), "asset.url")?;
        require(self.asset.bytes > 0, "asset.bytes")?;
        require(is_sha256(&self.asset.sha256), "asset.sha256")?;
        require(is_single_component(&self.tree.root), "tree.root")?;
        require(self.tree.files > 0, "tree.files")?;
        require(self.tree.directories > 0, "tree.directories")?;
        require(self.tree.bytes > 0, "tree.bytes")?;
        require(is_sha256(&self.tree.digest), "tree.digest")?;
        require(is_relative_path(&self.tree.executable), "tree.executable")?;
        require(is_sha256(&self.tree.executable_sha256), "tree.executableSha256")?;
        let team = &self.signing.team_id;
        require(
            team.len() == 10 && team.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit()),
            "signing.teamId",
        )
    }

    /// The asset URL, or the same asset name under `base_override` when the
    /// test and mirror hook is set: https only, or http on a loopback host.
    pub(crate) fn asset_url(&self, base_override: Option<&str>) -> Result<Url, PinError> {
        let Some(base) = base_override.filter(|base| !base.trim().is_empty()) else {
            return Url::parse(&self.asset.url).map_err(|_| PinError::Invalid("asset.url"));
        };
        let joined = format!("{}/{}", base.trim().trim_end_matches('/'), self.asset.name);
        let url = Url::parse(&joined).map_err(|e| PinError::BaseUrl(e.to_string()))?;
        if is_allowed_scheme(&url) {
            Ok(url)
        } else {
            Err(PinError::BaseUrl("https, or http on 127.0.0.1 or ::1".to_owned()))
        }
    }

    /// [`Self::asset_url`] with the hook read from the process environment.
    pub(crate) fn asset_url_from_environment(&self) -> Result<Url, PinError> {
        let base = std::env::var(RELEASE_BASE_URL_VARIABLE).ok();
        self.asset_url(base.as_deref())
    }
}

/// https anywhere; http only on a loopback address, for local test servers.
pub(crate) fn is_allowed_scheme(url: &Url) -> bool {
    match url.scheme() {
        "https" => true,
        "http" => matches!(
            url.host_str().map(|h| h.trim_start_matches('[').trim_end_matches(']')),
            Some(host) if host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
        ),
        _ => false,
    }
}

fn is_hex(text: &str, lengths: std::ops::RangeInclusive<usize>) -> bool {
    lengths.contains(&text.len()) && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

pub(crate) fn is_sha256(text: &str) -> bool {
    is_hex(text, 64..=64)
}

fn is_single_component(text: &str) -> bool {
    !text.is_empty() && text != "." && text != ".." && !text.contains(['/', '\\', '\0'])
}

fn is_relative_path(text: &str) -> bool {
    !text.is_empty()
        && !text.starts_with('/')
        && text.split('/').all(|part| !part.is_empty() && part != "." && part != "..")
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn committed() -> serde_json::Value {
        serde_json::from_str(PIN_TEXT).unwrap()
    }

    fn with(edit: impl FnOnce(&mut serde_json::Value)) -> Result<T3ReleasePin, PinError> {
        let mut value = committed();
        edit(&mut value);
        T3ReleasePin::parse(&value.to_string())
    }

    #[test]
    fn the_committed_pin_parses_and_validates() {
        let pin = t3_release_pin();
        assert_eq!(pin.version, "0.1.14");
        assert_eq!(pin.protocol, 2);
        assert_eq!(pin.migration, 130);
        assert_eq!(pin.asset.bytes, 150_171_916);
        assert_eq!(pin.tree.files, 3169);
        assert_eq!(pin.tree.executable, "t3");
        assert_eq!(pin.signing.team_id, "ARK85ZXQ4Z");
    }

    #[test]
    fn each_validation_rule_rejects_a_crafted_value() {
        let cases: Vec<(&str, Box<dyn FnOnce(&mut serde_json::Value)>)> = vec![
            ("asset.sha256", Box::new(|v| v["asset"]["sha256"] = json!("3C81".repeat(16)))),
            ("asset.sha256", Box::new(|v| v["asset"]["sha256"] = json!("ab"))),
            ("tree.digest", Box::new(|v| v["tree"]["digest"] = json!("z".repeat(64)))),
            ("tree.executableSha256", Box::new(|v| v["tree"]["executableSha256"] = json!(""))),
            ("commit", Box::new(|v| v["commit"] = json!("c0eed7"))),
            ("commit", Box::new(|v| v["commit"] = json!("C0EED732"))),
            ("provenanceCommit", Box::new(|v| v["provenanceCommit"] = json!("d0773a65"))),
            ("asset.bytes", Box::new(|v| v["asset"]["bytes"] = json!(0))),
            ("tree.bytes", Box::new(|v| v["tree"]["bytes"] = json!(0))),
            ("tree.root", Box::new(|v| v["tree"]["root"] = json!("a/b"))),
            ("tree.root", Box::new(|v| v["tree"]["root"] = json!(".."))),
            ("tree.executable", Box::new(|v| v["tree"]["executable"] = json!("/bin/t3"))),
            ("tree.executable", Box::new(|v| v["tree"]["executable"] = json!("../t3"))),
            ("asset.url", Box::new(|v| v["asset"]["url"] = json!("http://x/t3-0.1.14-darwin-arm64.tar.gz"))),
        ];
        for (field, edit) in cases {
            assert_eq!(with(edit), Err(PinError::Invalid(field)), "{field}");
        }
    }

    #[test]
    fn unknown_or_missing_fields_do_not_parse() {
        let extra = with(|v| v["mirror"] = serde_json::json!("x"));
        assert!(matches!(extra, Err(PinError::Parse(_))));
        let missing = with(|v| {
            v.as_object_mut().unwrap().remove("signing");
        });
        assert!(matches!(missing, Err(PinError::Parse(_))));
    }

    #[test]
    fn the_base_override_accepts_https_and_loopback_http_only() {
        let pin = t3_release_pin();
        assert_eq!(pin.asset_url(None).unwrap().as_str(), pin.asset.url);
        assert_eq!(pin.asset_url(Some("  ")).unwrap().as_str(), pin.asset.url);
        let mirror = pin.asset_url(Some("https://mirror.example/t3/")).unwrap();
        assert_eq!(mirror.as_str(), "https://mirror.example/t3/t3-0.1.14-darwin-arm64.tar.gz");
        for loopback in ["http://127.0.0.1:47339", "http://[::1]:8080/r"] {
            assert!(pin.asset_url(Some(loopback)).is_ok(), "{loopback}");
        }
        for refused in ["http://example.com", "http://localhost:1", "ftp://127.0.0.1", "nonsense"] {
            assert!(
                matches!(pin.asset_url(Some(refused)), Err(PinError::BaseUrl(_))),
                "{refused}"
            );
        }
    }
}
