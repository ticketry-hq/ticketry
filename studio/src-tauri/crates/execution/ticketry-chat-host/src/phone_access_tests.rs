use serde_json::json;

use super::*;
use crate::phone_pairing::pairing_url_for_test;
use crate::phone_qr::qr_data_uri;
use crate::test_phone_fake::{PhoneFake, CANNED_CREDENTIAL};

const ORIGIN: &str = "https://phone.example.ts.net";

fn access(fake: &PhoneFake) -> PhoneAccess {
    PhoneAccess::for_config(fake.config())
}

#[tokio::test]
async fn mint_runs_the_narrow_argv_against_the_sidecar_home() {
    let fake = PhoneFake::new();
    let config = fake.config();
    let pairing = access(&fake).mint_pairing(ORIGIN).await.unwrap();
    let home = config.t3_home();
    assert_eq!(
        fake.argv_log(),
        [format!(
            "auth pairing create --json --scope orchestration:read --scope orchestration:operate \
             --ttl 5m --label ticketry-phone --base-dir {}",
            home.display()
        )]
    );
    assert_eq!(fake.env_log(), [format!("{} false", home.display())]);
    assert_eq!(pairing.id(), "pair-1");
    assert_eq!(pairing.expires_at(), "2026-12-08T10:05:00.000Z");
    let url = pairing_url_for_test(ORIGIN, CANNED_CREDENTIAL);
    assert_eq!(
        url,
        "https://phone.example.ts.net/pair#token=phone-secret%2BZq%2F9"
    );
    assert_eq!(pairing.qr_image(), qr_data_uri(&url).unwrap());
}

#[tokio::test]
async fn mint_refuses_output_without_a_credential() {
    let fake = PhoneFake::new();
    fake.set_pairing_create(&json!({"id": "p", "credential": "", "expiresAt": "x"}));
    assert_eq!(
        access(&fake).mint_pairing(ORIGIN).await.unwrap_err(),
        PhoneAccessError::Unreadable
    );
    fake.set_pairing_create(&json!({"id": "p"}));
    assert_eq!(
        access(&fake).mint_pairing(ORIGIN).await.unwrap_err(),
        PhoneAccessError::Unreadable
    );
}

#[tokio::test]
async fn no_phone_error_or_debug_contains_cli_output() {
    let fake = PhoneFake::new();
    let pairing = access(&fake).mint_pairing(ORIGIN).await.unwrap();
    let debug = format!("{pairing:?}");
    assert!(debug.contains("qr_image: [redacted]"), "{debug}");
    let encoded = "phone-secret%2BZq%2F9";
    for text in [debug.as_str(), pairing.qr_image(), pairing.id()] {
        assert!(!text.contains("phone-secret"), "{text}");
        assert!(!text.contains(encoded));
    }

    let leaked = format!("{{\"credential\":\"{CANNED_CREDENTIAL}\"}}");
    for subcommand in [
        "pairing-create",
        "pairing-list",
        "session-list",
        "connect-status",
    ] {
        fake.fail(subcommand, 7, &leaked);
    }
    let phone = access(&fake);
    let errors = [
        phone.mint_pairing(ORIGIN).await.unwrap_err(),
        phone.pairing_still_open("pair-1").await.unwrap_err(),
        phone.list_devices().await.unwrap_err(),
        phone.connect_status().await.unwrap_err(),
    ];
    let every_variant = [
        PhoneAccessError::CouldNotStart,
        PhoneAccessError::TimedOut,
        PhoneAccessError::Failed { status: Some(7) },
        PhoneAccessError::Failed { status: None },
        PhoneAccessError::Unreadable,
        PhoneAccessError::HostNotServing,
        PhoneAccessError::AddressMissing,
        PhoneAccessError::AddressNotUsable,
        PhoneAccessError::RouteUnreadable,
        PhoneAccessError::RouteNotSaved,
        PhoneAccessError::InvalidAddress("loopback"),
    ];
    for error in errors.iter().chain(every_variant.iter()) {
        let text = format!("{error} {error:?} {}", error.code());
        assert!(!text.contains("phone-secret"), "{text}");
        assert!(!text.contains("credential"), "{text}");
    }
    assert_eq!(errors[0], PhoneAccessError::Failed { status: Some(7) });
}

#[test]
fn every_auth_error_maps_to_its_phone_error_and_code() {
    for (auth, phone, code) in [
        (
            AuthError::CouldNotStart,
            PhoneAccessError::CouldNotStart,
            "couldNotStart",
        ),
        (AuthError::TimedOut, PhoneAccessError::TimedOut, "timedOut"),
        (
            AuthError::Failed { status: Some(2) },
            PhoneAccessError::Failed { status: Some(2) },
            "failed",
        ),
        (
            AuthError::Unreadable,
            PhoneAccessError::Unreadable,
            "unreadable",
        ),
    ] {
        let mapped = PhoneAccessError::from(auth);
        assert_eq!(mapped, phone);
        assert_eq!(mapped.code(), code);
    }
    for (error, code) in [
        (PhoneAccessError::HostNotServing, "hostNotReady"),
        (PhoneAccessError::AddressMissing, "addressMissing"),
        (PhoneAccessError::AddressNotUsable, "addressNotUsable"),
        (PhoneAccessError::RouteUnreadable, "routeUnreadable"),
        (PhoneAccessError::RouteNotSaved, "routeNotSaved"),
    ] {
        assert_eq!(error.code(), code);
    }
    for why in ["empty", "scheme", "host", "loopback", "path"] {
        assert_eq!(
            PhoneAccessError::InvalidAddress(why).code(),
            format!("invalidAddress.{why}")
        );
    }
}

#[tokio::test]
async fn pairing_is_open_only_while_listed() {
    let fake = PhoneFake::new();
    let phone = access(&fake);
    fake.set_pairings(&json!([{"id": "pair-1", "label": "ticketry-phone",
        "scopes": [], "createdAt": "a", "expiresAt": "b"}]));
    assert_eq!(phone.pairing_still_open("pair-1").await, Ok(true));
    fake.set_pairings(&json!([]));
    assert_eq!(phone.pairing_still_open("pair-1").await, Ok(false));
}

#[tokio::test]
async fn withdraw_treats_not_found_as_done() {
    let fake = PhoneFake::new();
    let config = fake.config();
    // The pinned CLI exits 0 and says no active credential was found.
    fake.answer(
        "pairing-revoke",
        "No active pairing credential found for id 'gone'.\n",
    );
    assert_eq!(access(&fake).withdraw_pairing("gone").await, Ok(()));
    assert_eq!(
        fake.argv_log(),
        [format!(
            "auth pairing revoke gone --base-dir {}",
            config.t3_home().display()
        )]
    );
    fake.fail("pairing-revoke", 1, "");
    assert_eq!(
        access(&fake).withdraw_pairing("gone").await,
        Err(PhoneAccessError::Failed { status: Some(1) })
    );
}

#[tokio::test]
async fn withdraw_then_mint_runs_revoke_before_create() {
    let fake = PhoneFake::new();
    let phone = access(&fake);
    phone.withdraw_pairing("pair-0").await.unwrap();
    phone.mint_pairing(ORIGIN).await.unwrap();
    let verbs: Vec<String> = fake
        .argv_log()
        .iter()
        .map(|line| {
            line.split_whitespace()
                .take(3)
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect();
    assert_eq!(verbs, ["auth pairing revoke", "auth pairing create"]);
}

#[test]
fn the_cli_hint_names_the_pinned_executable_and_home() {
    let fake = PhoneFake::new();
    let config = fake.config();
    let (executable, home) = access(&fake).cli_hint();
    assert_eq!(executable, config.executable());
    assert!(executable.is_absolute());
    assert_eq!(home, config.t3_home());
}

#[test]
fn phone_modules_never_print() {
    let sources = [
        ("phone_access.rs", include_str!("phone_access.rs")),
        ("phone_pairing.rs", include_str!("phone_pairing.rs")),
        ("phone_qr.rs", include_str!("phone_qr.rs")),
        ("phone_devices.rs", include_str!("phone_devices.rs")),
        ("phone_route.rs", include_str!("phone_route.rs")),
        (
            "phone_address_check.rs",
            include_str!("phone_address_check.rs"),
        ),
        ("t3_connect_status.rs", include_str!("t3_connect_status.rs")),
        ("phone_app_pin.rs", include_str!("phone_app_pin.rs")),
    ];
    let forbidden = [
        concat!("eprint", "ln!"),
        concat!("print", "ln!"),
        concat!("print", "!"),
        concat!("eprint", "!"),
        concat!("dbg", "!"),
        concat!("log", "::"),
        concat!("tracing", "::"),
        concat!("revoke", "_session"),
    ];
    for (name, source) in sources {
        for token in forbidden {
            assert!(!source.contains(token), "{name} contains {token}");
        }
    }
}
