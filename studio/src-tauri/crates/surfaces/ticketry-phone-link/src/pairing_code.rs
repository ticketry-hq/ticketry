//! The short code a person carries from the Mac to a phone.
//!
//! At most one code waits at a time, in memory only. It pairs one phone,
//! lasts five minutes and is dropped after five wrong tries.

use std::sync::{Mutex, MutexGuard, PoisonError};

use chrono::{DateTime, Duration, SecondsFormat, Utc};
use rand::Rng;
use serde::Serialize;

use crate::admission::same_bytes;

/// Letters and digits nobody mistakes for one another.
const ALPHABET: &[u8] = b"ABCDEFGHJKMNPQRSTUVWXYZ23456789";
const CODE_LENGTH: usize = 8;
const WRONG_TRIES: u8 = 5;

fn lifetime() -> Duration {
    Duration::minutes(5)
}

/// A code to type on the phone, and the address to type with it.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PairingCode {
    /// `XXXX-XXXX`.
    pub code: String,
    pub address: String,
    /// RFC 3339.
    pub expires_at: String,
}

struct WaitingCode {
    code: String,
    expires_at: DateTime<Utc>,
    wrong_tries: u8,
}

pub(crate) struct PairingCodes {
    waiting: Mutex<Option<WaitingCode>>,
    fixed: Option<String>,
}

impl PairingCodes {
    pub(crate) fn new(fixed: Option<&str>) -> Self {
        Self {
            waiting: Mutex::new(None),
            fixed: fixed.map(plain).filter(|code| !code.is_empty()),
        }
    }

    /// Mints a code, replacing any that still waits.
    pub(crate) fn create(&self, address: String, now: DateTime<Utc>) -> PairingCode {
        let mut random = rand::thread_rng();
        let code: String = (0..CODE_LENGTH)
            .map(|_| ALPHABET[random.gen_range(0..ALPHABET.len())] as char)
            .collect();
        let expires_at = now + lifetime();
        let shown = format!("{}-{}", &code[..4], &code[4..]);
        *self.waiting() = Some(WaitingCode {
            code,
            expires_at,
            wrong_tries: 0,
        });
        PairingCode {
            code: shown,
            address,
            expires_at: expires_at.to_rfc3339_opts(SecondsFormat::Secs, true),
        }
    }

    /// True once for the waiting code. Case and dashes do not matter.
    pub(crate) fn redeem(&self, typed: &str, now: DateTime<Utc>) -> bool {
        let typed = plain(typed);
        if self
            .fixed
            .as_ref()
            .is_some_and(|fixed| same_bytes(fixed.as_bytes(), typed.as_bytes()))
        {
            return true;
        }
        let mut waiting = self.waiting();
        let Some(code) = waiting.as_mut() else {
            return false;
        };
        if now >= code.expires_at {
            *waiting = None;
            return false;
        }
        if same_bytes(code.code.as_bytes(), typed.as_bytes()) {
            *waiting = None;
            return true;
        }
        code.wrong_tries += 1;
        if code.wrong_tries >= WRONG_TRIES {
            *waiting = None;
        }
        false
    }

    pub(crate) fn drop_waiting(&self) {
        *self.waiting() = None;
    }

    fn waiting(&self) -> MutexGuard<'_, Option<WaitingCode>> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn plain(code: &str) -> String {
    code.chars()
        .filter(|character| *character != '-' && !character.is_whitespace())
        .collect::<String>()
        .to_uppercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn created(codes: &PairingCodes, now: DateTime<Utc>) -> String {
        codes.create("http://127.0.0.1:1".to_owned(), now).code
    }

    #[test]
    fn a_code_reads_as_two_groups_without_lookalikes() {
        let codes = PairingCodes::new(None);
        for _ in 0..50 {
            let code = created(&codes, Utc::now());
            let (left, right) = code.split_once('-').unwrap();
            assert_eq!((left.len(), right.len()), (4, 4), "{code}");
            assert!(
                !code.contains(['0', 'O', '1', 'I', 'L']),
                "{code} has a look-alike"
            );
        }
    }

    #[test]
    fn a_code_works_once_until_it_expires() {
        let codes = PairingCodes::new(None);
        let now = Utc::now();
        let code = created(&codes, now);
        let last_moment = now + Duration::minutes(5) - Duration::seconds(1);
        assert!(codes.redeem(&code, last_moment));
        assert!(!codes.redeem(&code, last_moment), "used");

        let code = created(&codes, now);
        assert!(!codes.redeem(&code, now + Duration::minutes(5)), "expired");
        assert!(!codes.redeem(&code, now), "an expired code is gone");
    }

    #[test]
    fn a_new_code_replaces_the_one_before_it() {
        let codes = PairingCodes::new(None);
        let now = Utc::now();
        let first = created(&codes, now);
        let second = created(&codes, now);
        assert!(!codes.redeem(&first, now));
        assert!(codes.redeem(&second, now));
    }

    #[test]
    fn five_wrong_tries_drop_the_code() {
        let codes = PairingCodes::new(None);
        let now = Utc::now();
        let code = created(&codes, now);
        for _ in 0..4 {
            assert!(!codes.redeem("wrong", now));
        }
        assert!(codes.redeem(&code, now), "four wrong tries are forgiven");

        let code = created(&codes, now);
        for _ in 0..5 {
            assert!(!codes.redeem("wrong", now));
        }
        assert!(!codes.redeem(&code, now));
    }

    #[test]
    fn a_fixed_code_never_runs_out() {
        let codes = PairingCodes::new(Some("test-code"));
        let now = Utc::now();
        for _ in 0..7 {
            assert!(!codes.redeem("wrong", now));
        }
        assert!(codes.redeem("TESTCODE", now));
        assert!(codes.redeem("test-code", now + Duration::days(30)));
        assert!(
            !PairingCodes::new(Some(" ")).redeem("", now),
            "blank is no code"
        );
    }
}
