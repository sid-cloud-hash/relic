
use super::is_app_url;

#[test]
fn navigation_is_limited_to_bundled_origins() {
    assert!(is_app_url(
        &tauri::Url::parse("tauri://localhost/index.html").unwrap()
    ));
    assert!(is_app_url(
        &tauri::Url::parse("http://tauri.localhost/index.html").unwrap()
    ));
    assert!(!is_app_url(
        &tauri::Url::parse("https://example.com/").unwrap()
    ));
    assert!(!is_app_url(
        &tauri::Url::parse("file:///C:/Windows/System32/calc.exe").unwrap()
    ));
    assert!(!is_app_url(
        &tauri::Url::parse("javascript:alert(1)").unwrap()
    ));
}

#[test]
fn navigation_rejects_lookalike_local_origins() {
    // Another loopback port is a different origin and could be served by
    // any local process, so it must not inherit the app's command access.
    assert!(!is_app_url(
        &tauri::Url::parse("http://tauri.localhost:8080/").unwrap()
    ));
    assert!(!is_app_url(
        &tauri::Url::parse("tauri://evil.example/index.html").unwrap()
    ));
    assert!(!is_app_url(
        &tauri::Url::parse("tauri://localhost:8080/index.html").unwrap()
    ));
    assert!(!is_app_url(
        &tauri::Url::parse("https://tauri.localhost/").unwrap()
    ));
    assert_eq!(
        is_app_url(&tauri::Url::parse("http://localhost:5173/").unwrap()),
        cfg!(dev)
    );
}
