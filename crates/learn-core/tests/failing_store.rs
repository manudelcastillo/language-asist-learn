use learn_core::Error;
use learn_core::secrets::{FailingSecretStore, SecretStore};

#[test]
fn failing_store_is_reachable_and_always_unavailable() {
    let store = FailingSecretStore;
    assert!(matches!(
        store.get("a"),
        Err(Error::SecretStoreUnavailable(_))
    ));
    assert!(matches!(
        store.set("a", "b"),
        Err(Error::SecretStoreUnavailable(_))
    ));
    assert!(matches!(
        store.delete("a"),
        Err(Error::SecretStoreUnavailable(_))
    ));
}
