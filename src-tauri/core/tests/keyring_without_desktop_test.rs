//! Without the `desktop` feature the core has no OS keyring of its own: saved
//! passphrases go to the store the calling program sets in `keyring-core`, and
//! with none set, saving is unavailable.

// `mock-keyring` installs a store itself, so "none set" can't be shown with it.
#![cfg(all(not(feature = "desktop"), not(feature = "mock-keyring")))]

use hoplodex_core::services::keyring::Keyring;
use hoplodex_core::services::passphrase::Passphrase;

const SERVICE: &str = "io.github.exodious.HoploDex";
const DATABASE_ID: &str = "0123456789abcdef";

// One test, not two: keyring-core's default store is process-wide.
#[test]
fn saved_passphrases_use_the_callers_store_and_without_one_are_unavailable() {
    let store = keyring_core::mock::Store::new().unwrap();
    keyring_core::set_default_store(store.clone());
    let keyring = Keyring::system();
    assert!(keyring.is_available());

    keyring.save(DATABASE_ID, &Passphrase::from_input("a test passphrase".into())).unwrap();
    // Read from the store itself, not through the default: it is the one used.
    let user = format!("passphrase:{DATABASE_ID}");
    let entry =
        keyring_core::api::CredentialStoreApi::build(&*store, SERVICE, &user, None).unwrap();
    assert_eq!(entry.get_password().unwrap(), "a test passphrase");
    assert_eq!(keyring.load(DATABASE_ID).unwrap().as_str(), "a test passphrase");
    keyring.forget(DATABASE_ID).unwrap();
    assert!(keyring.load(DATABASE_ID).is_none());
    assert!(matches!(entry.get_password(), Err(keyring_core::Error::NoEntry)));

    keyring_core::unset_default_store();
    let keyring = Keyring::system();
    assert!(!keyring.is_available());
    let refused =
        keyring.save(DATABASE_ID, &Passphrase::from_input("a test passphrase".into())).unwrap_err();
    assert_eq!(refused.code, "KEYRING_UNAVAILABLE");
}
