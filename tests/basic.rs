use cannelia_install::backend;

#[test]
fn catalog_loads() {
    let _ = backend::load_catalog();
}

#[test]
fn flatpak_detection() {
    assert!(backend::is_flatpak("com.example.App"));
    assert!(!backend::is_flatpak("htop"));
}

#[test]
fn updates_count() {
    let (total, _names) = backend::count_updates();
    let _ = total;
}

#[test]
fn settings_roundtrip() {
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let temp_config = std::env::temp_dir().join(format!(
        "cannelia-install-test-{}-{}",
        std::process::id(),
        unique
    ));
    let prev_xdg = std::env::var_os("XDG_CONFIG_HOME");
    std::env::set_var("XDG_CONFIG_HOME", &temp_config);

    let s = backend::Settings::default();
    backend::save_settings(&s);
    let loaded = backend::load_settings();

    match prev_xdg {
        Some(val) => std::env::set_var("XDG_CONFIG_HOME", val),
        None => std::env::remove_var("XDG_CONFIG_HOME"),
    }
    let _ = std::fs::remove_dir_all(&temp_config);

    assert_eq!(loaded.confirm_batch_action, s.confirm_batch_action);
}

#[test]
fn installed_ids_not_empty() {
    let ids = backend::installed_ids();
    assert!(!ids.is_empty());
}

#[test]
fn validation() {
    assert!(!backend::run_install(""));
    assert!(!backend::run_install("invalid id with spaces"));
}

#[test]
fn flathub_remote() {
    let _ = backend::flathub_user_remote_available();
}

#[test]
fn appimage_inventory() {
    let _ = backend::appimage_inventory();
}

#[test]
fn assert_safe_apt_removal_empty() {
    assert!(backend::assert_safe_apt_removal(&[]).is_ok());
}
