use cannelia_install::backend;

#[test]
fn test_safe_removal_checks() {
    // Empty list is always safe
    assert!(backend::assert_safe_apt_removal(&[]).is_ok());

    // Protected critical packages should be blocked
    let blocked_result =
        backend::assert_safe_apt_removal(&["lightdm".to_string(), "xorg".to_string()]);
    assert!(blocked_result.is_err());
    let err_msg = blocked_result.unwrap_err();
    assert!(err_msg.contains("Remoção bloqueada"));
}

#[test]
fn test_catalog_fallback_and_fields() {
    let catalog = backend::load_catalog();
    assert!(
        !catalog.is_empty(),
        "Catalog should contain items either from disk or embedded"
    );

    // Check first item fields
    let first = &catalog[0];
    assert!(!first.id.is_empty());
    assert!(!first.name.is_empty());
}
