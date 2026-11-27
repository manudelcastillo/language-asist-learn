use learn_core::secrets::{KeyringSecretStore, SecretStore};

#[test]
#[ignore = "requiere un llavero del sistema (Secret Service) desbloqueado"]
fn keyring_roundtrip() {
    let store = KeyringSecretStore::new("language-asist-learn-test");
    store.set("roundtrip", "valor-secreto").unwrap();
    assert_eq!(
        store.get("roundtrip").unwrap().as_deref(),
        Some("valor-secreto")
    );
    store.delete("roundtrip").unwrap();
    assert_eq!(store.get("roundtrip").unwrap(), None);
    store.delete("roundtrip").unwrap();
}
