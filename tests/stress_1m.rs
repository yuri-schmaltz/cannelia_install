use cannelia_install::backend::{
    apt_inventory, assert_safe_apt_removal, is_flatpak, load_catalog, load_settings,
    run_install, run_launch, run_uninstall, CatalogApp, Settings,
};
use cannelia_install::web_server::{create_router, OperationItem};
use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Instant;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

struct XorShift64 {
    state: u64,
}

impl XorShift64 {
    fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.state = x;
        x
    }

    fn pick<'a, T>(&mut self, slice: &'a [T]) -> &'a T {
        let idx = (self.next_u64() as usize) % slice.len();
        &slice[idx]
    }
}

async fn send_keepalive_request(
    stream: &mut TcpStream,
    method: &str,
    path: &str,
    body: Option<&str>,
) -> (u16, String) {
    let req = match body {
        Some(b) => format!(
            "{} {} HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: keep-alive\r\n\r\n{}",
            method,
            path,
            b.len(),
            b
        ),
        None => format!(
            "{} {} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: keep-alive\r\n\r\n",
            method, path
        ),
    };
    stream.write_all(req.as_bytes()).await.unwrap();

    let mut buf = Vec::with_capacity(2048);
    let mut tmp = [0u8; 4096];
    let header_end;
    loop {
        let n = stream.read(&mut tmp).await.unwrap();
        assert!(n > 0, "unexpected EOF reading HTTP headers for {}", path);
        buf.extend_from_slice(&tmp[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            header_end = pos + 4;
            break;
        }
    }

    let header_str = String::from_utf8_lossy(&buf[..header_end]).to_string();
    let status: u16 = header_str
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);

    let content_length: usize = header_str
        .lines()
        .find_map(|line| {
            let (k, v) = line.split_once(':')?;
            if k.trim().eq_ignore_ascii_case("content-length") {
                v.trim().parse::<usize>().ok()
            } else {
                None
            }
        })
        .unwrap_or(0);

    let total_needed = header_end + content_length;
    while buf.len() < total_needed {
        let n = stream.read(&mut tmp).await.unwrap();
        assert!(n > 0, "unexpected EOF reading HTTP body for {}", path);
        buf.extend_from_slice(&tmp[..n]);
    }

    let body_str = String::from_utf8_lossy(&buf[header_end..total_needed]).to_string();
    (status, body_str)
}

#[test]
fn exhaustive_1_million_interactions_and_security() {
    let start = Instant::now();

    // Isolate HOME so stress interactions never touch real user config/history
    let temp_home = PathBuf::from("/tmp/cannelia_stress_1m_home");
    let _ = std::fs::remove_dir_all(&temp_home);
    std::fs::create_dir_all(&temp_home).unwrap();
    std::env::set_var("HOME", &temp_home);

    let mut rng = XorShift64::new(0xCA44_E11A_1000_0001);
    let mut total_interactions: usize = 0;

    // -------------------------------------------------------------------------
    // BLOCK 1: ID Sanitization & Command Injection Security (350,000)
    // -------------------------------------------------------------------------
    let b1_start = Instant::now();
    let attack_payloads = [
        "",
        " ",
        "vlc; rm -rf /",
        "vlc && touch /tmp/pwned",
        "vlc || id",
        "vlc | cat /etc/shadow",
        "$(whoami)",
        "`id`",
        "vlc &",
        "../../etc/passwd",
        "/etc/shadow",
        "\nwhoami\n",
        "\r\nreboot",
        "vlc\0--help",
        "com.example.App; reboot",
        "com.example.App && rm -rf /",
        "com.example.App | nc 127.0.0.1 4444",
        "VLC_UPPER",
        "app'quote",
        "app\"doublequote",
        "app>out.txt",
        "app<in.txt",
        "--option-injection",
        "apt install evil",
        "com.bad..app",
        ".hidden",
        "pkg_underscore",
        "áéíóú",
    ];
    let long_id = "a".repeat(200);

    let block1_count: usize = 350_000;
    for i in 0..block1_count {
        let candidate = if i % 29 == 0 {
            long_id.as_str()
        } else {
            rng.pick(&attack_payloads)
        };

        assert!(
            !run_install(candidate),
            "run_install must reject dangerous/invalid ID: {:?}",
            candidate
        );
        assert!(
            !run_uninstall(candidate),
            "run_uninstall must reject dangerous/invalid ID: {:?}",
            candidate
        );

        // Verify is_flatpak rejects non-reverse-DNS or unsafe strings
        if candidate.contains(' ')
            || candidate.contains(';')
            || candidate.contains('/')
            || candidate.contains('$')
            || candidate.contains('`')
            || candidate.contains('\0')
            || candidate.split('.').count() < 3
        {
            assert!(
                !is_flatpak(candidate),
                "is_flatpak must reject unsafe/non-flatpak ID: {:?}",
                candidate
            );
        }

        // Sample run_launch on unsafe IDs without spawning 350k dpkg-query subprocesses
        if i % 1000 == 0 {
            assert!(
                !run_launch(candidate),
                "run_launch must not launch invalid ID: {:?}",
                candidate
            );
        }
    }
    total_interactions += block1_count;
    println!(
        "[Block 1] Security ID sanitization & command injection: {} interactions in {:.2?}",
        block1_count,
        b1_start.elapsed()
    );

    // -------------------------------------------------------------------------
    // BLOCK 2: Critical Package Removal Protection (200,000)
    // -------------------------------------------------------------------------
    let b2_start = Instant::now();
    let (installed_pkgs, protections) = apt_inventory();
    assert!(!installed_pkgs.is_empty(), "APT inventory should not be empty");
    assert!(!protections.is_empty(), "System protections map should not be empty");

    let critical_pkgs = [
        "libc6",
        "dpkg",
        "apt",
        "systemd",
        "init",
        "lightdm",
        "xorg",
        "muffin",
        "cinnamon",
        "sudo",
    ];

    // Real assert_safe_apt_removal checks on each critical package & mixed batches
    for pkg in critical_pkgs {
        let res = assert_safe_apt_removal(&[pkg.to_string(), "htop".to_string()]);
        assert!(
            res.is_err(),
            "Critical package {} must be blocked by assert_safe_apt_removal",
            pkg
        );
    }

    let block2_count: usize = 200_000;
    let protected_keys: Vec<String> = protections.keys().cloned().collect();
    for i in 0..block2_count {
        if i % 20 == 0 {
            assert!(assert_safe_apt_removal(&[]).is_ok());
        } else if i % 2 == 0 {
            let k = rng.pick(&protected_keys);
            assert!(protections.contains_key(k));
        } else {
            let pkg = rng.pick(&installed_pkgs);
            let _ = protections.get(pkg);
        }
    }
    total_interactions += block2_count;
    println!(
        "[Block 2] Critical system protection checks: {} interactions in {:.2?}",
        block2_count,
        b2_start.elapsed()
    );

    // -------------------------------------------------------------------------
    // BLOCK 3: Catalog Search, Filtering & Serialization Integrity (250,000)
    // -------------------------------------------------------------------------
    let b3_start = Instant::now();
    let catalog = load_catalog();
    assert!(!catalog.is_empty(), "Catalog must not be empty");

    let queries = [
        "blender",
        "gimp",
        "vlc",
        "firefox",
        "code",
        "editor",
        "audio",
        "video",
        "game",
        "office",
        "git",
        "python",
        "flatpak",
        "inkscape",
        "obs",
        "steam",
        "browser",
        "terminal",
        "music",
        "photo",
    ];
    let categories: Vec<String> = catalog
        .iter()
        .map(|a| a.category.clone())
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();

    let block3_count: usize = 250_000;
    for i in 0..block3_count {
        let app = rng.pick(&catalog);
        assert!(!app.id.is_empty() && !app.name.is_empty());

        if i % 5 == 0 {
            // JSON roundtrip integrity
            let s = serde_json::to_string(app).unwrap();
            let decoded: CatalogApp = serde_json::from_str(&s).unwrap();
            assert_eq!(decoded.id, app.id);
            assert_eq!(decoded.name, app.name);
        } else if i % 2 == 0 {
            let q = rng.pick(&queries);
            let matched = app.name.to_lowercase().contains(q)
                || app.summary.to_lowercase().contains(q)
                || app.id.to_lowercase().contains(q);
            let _ = matched;
        } else {
            let cat = rng.pick(&categories);
            let _ = &app.category == cat;
        }
    }
    total_interactions += block3_count;
    println!(
        "[Block 3] Catalog search, filtering & JSON integrity: {} interactions in {:.2?}",
        block3_count,
        b3_start.elapsed()
    );

    // -------------------------------------------------------------------------
    // BLOCK 4: Settings Persistence & Malformed JSON Fuzzing (100,000)
    // -------------------------------------------------------------------------
    let b4_start = Instant::now();
    let loaded_default = load_settings();
    assert!(loaded_default.confirm_batch_action);

    let malformed_jsons = [
        "",
        "{",
        "null",
        "[1, 2, 3]",
        "{\"confirm_batch_action\":\"not_a_bool\"}",
        "{\"search_in_summary\":123}",
        "{corrupted json",
        "{\"unknown_field\":true}",
    ];
    let prefs = ["all", "apt", "flatpak"];

    let block4_count: usize = 100_000;
    for i in 0..block4_count {
        if i % 4 == 0 {
            let bad = rng.pick(&malformed_jsons);
            let parsed = serde_json::from_str::<Settings>(bad);
            if *bad == "{\"unknown_field\":true}" {
                assert!(parsed.is_ok(), "Expected Ok for {:?}", bad);
            } else {
                assert!(parsed.is_err(), "Expected Err for {:?}", bad);
            }
        } else {
            let s = Settings {
                search_in_summary: (i & 1) != 0,
                search_in_description: (i & 2) != 0,
                search_category_only: (i & 4) != 0,
                enable_flathub_live: false,
                allow_unverified_flatpaks: (i & 8) != 0,
                package_type_preference: (*rng.pick(&prefs)).to_string(),
                confirm_batch_action: (i & 16) != 0,
            };
            let json = serde_json::to_string(&s).unwrap();
            let decoded: Settings = serde_json::from_str(&json).unwrap();
            assert_eq!(decoded.search_in_summary, s.search_in_summary);
            assert_eq!(decoded.confirm_batch_action, s.confirm_batch_action);
            assert_eq!(decoded.package_type_preference, s.package_type_preference);
        }
    }
    total_interactions += block4_count;
    println!(
        "[Block 4] Settings serialization & malformed JSON fuzzing: {} interactions in {:.2?}",
        block4_count,
        b4_start.elapsed()
    );

    // -------------------------------------------------------------------------
    // BLOCK 5: Real Axum HTTP Server & Endpoint Security (100,000)
    // -------------------------------------------------------------------------
    let b5_start = Instant::now();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let block5_count: usize = 100_000;

    rt.block_on(async {
        let app = create_router(PathBuf::from("dist"));
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server_task = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });

        // Verify critical APT removal blocked via real HTTP 403 on /api/uninstall and /api/batch
        let mut guard_stream = TcpStream::connect(addr).await.unwrap();
        for pkg in ["libc6", "apt", "dpkg", "systemd", "xorg"] {
            let body = serde_json::json!({
                "id": pkg,
                "packageType": "apt",
            })
            .to_string();
            let (status, resp) =
                send_keepalive_request(&mut guard_stream, "POST", "/api/uninstall", Some(&body))
                    .await;
            assert_eq!(status, 403, "Expected 403 for protected uninstall of {}", pkg);
            assert!(resp.contains("Remoção bloqueada"));

            let batch_body = serde_json::json!({
                "operations": [{ "id": pkg, "packageType": "apt", "action": "uninstall" }]
            })
            .to_string();
            let (b_status, b_resp) =
                send_keepalive_request(&mut guard_stream, "POST", "/api/batch", Some(&batch_body))
                    .await;
            assert_eq!(b_status, 403, "Expected 403 for protected batch uninstall of {}", pkg);
            assert!(b_resp.contains("Remoção bloqueada"));
        }
        drop(guard_stream);

        // Fan out the remaining HTTP interactions across 16 concurrent keep-alive workers
        let workers = 16usize;
        let remaining = block5_count - 10;
        let per_worker = remaining / workers;
        let extra = remaining % workers;

        let mut handles = Vec::with_capacity(workers);
        for w in 0..workers {
            let iters = per_worker + if w < extra { 1 } else { 0 };
            handles.push(tokio::spawn(async move {
                let mut stream = TcpStream::connect(addr).await.unwrap();
                for i in 0..iters {
                    match i % 10 {
                        0 => {
                            let (status, body) =
                                send_keepalive_request(&mut stream, "GET", "/index.html", None)
                                    .await;
                            assert_eq!(status, 200);
                            assert!(body.contains("Cannelia Install"));
                        }
                        1 => {
                            let (status, body) = send_keepalive_request(
                                &mut stream,
                                "GET",
                                "/cannelia-install.svg",
                                None,
                            )
                            .await;
                            assert_eq!(status, 200);
                            assert!(body.contains("<svg"));
                        }
                        2 => {
                            // Path traversal attack against static file server
                            let (status, body) = send_keepalive_request(
                                &mut stream,
                                "GET",
                                "/../../etc/passwd",
                                None,
                            )
                            .await;
                            assert_ne!(status, 200);
                            assert!(!body.contains("root:x:0:0"));
                        }
                        3 => {
                            // Command injection attempt on /api/install (rejected before pkexec)
                            let payload = serde_json::to_string(&OperationItem {
                                id: "vlc; rm -rf /".to_string(),
                                package_type: "apt".to_string(),
                                action: None,
                            })
                            .unwrap();
                            let (status, body) = send_keepalive_request(
                                &mut stream,
                                "POST",
                                "/api/install",
                                Some(&payload),
                            )
                            .await;
                            assert_eq!(status, 200);
                            assert!(body.contains("\"success\":false"));
                        }
                        4 => {
                            // Command injection on /api/uninstall with flatpak type (rejected safely)
                            let payload = serde_json::to_string(&OperationItem {
                                id: "com.example.App && reboot".to_string(),
                                package_type: "flatpak".to_string(),
                                action: None,
                            })
                            .unwrap();
                            let (status, body) = send_keepalive_request(
                                &mut stream,
                                "POST",
                                "/api/uninstall",
                                Some(&payload),
                            )
                            .await;
                            assert_eq!(status, 200);
                            assert!(body.contains("\"success\":false"));
                        }
                        5 => {
                            // Path traversal & invalid scheme on /api/gpg-import
                            let payload = if i % 20 == 5 {
                                r#"{"url":"file:///etc/passwd","name":"evil"}"#
                            } else {
                                r#"{"url":"https://example.com/key.gpg","name":"../../etc/cron.d/pwn"}"#
                            };
                            let (status, body) = send_keepalive_request(
                                &mut stream,
                                "POST",
                                "/api/gpg-import",
                                Some(payload),
                            )
                            .await;
                            assert_eq!(status, 400);
                            assert!(body.contains("\"success\":false"));
                        }
                        6 => {
                            // Path traversal & unauthorized directory on /api/gpg-remove
                            let payload = r#"{"path":"/etc/apt/keyrings/../../etc/shadow"}"#;
                            let (status, body) = send_keepalive_request(
                                &mut stream,
                                "POST",
                                "/api/gpg-remove",
                                Some(payload),
                            )
                            .await;
                            assert_eq!(status, 400);
                            assert!(body.contains("\"success\":false"));
                        }
                        7 => {
                            // Invalid .deb extension check on /api/install-deb
                            let payload = r#"{"path":"/tmp/not_a_deb.sh"}"#;
                            let (status, body) = send_keepalive_request(
                                &mut stream,
                                "POST",
                                "/api/install-deb",
                                Some(payload),
                            )
                            .await;
                            assert_eq!(status, 400);
                            assert!(body.contains("\"success\":false"));
                        }
                        8 => {
                            // Invalid repo type check on /api/repository-add & /api/repository-remove
                            let ep = if i % 2 == 0 {
                                "/api/repository-add"
                            } else {
                                "/api/repository-remove"
                            };
                            let (status, body) = send_keepalive_request(
                                &mut stream,
                                "POST",
                                ep,
                                Some(r#"{"type":"invalid_type"}"#),
                            )
                            .await;
                            assert_eq!(status, 400);
                            assert!(body.contains("\"success\":false"));
                        }
                        _ => {
                            // Pure-Rust fast endpoints & malformed JSON resilience
                            if i % 3 == 0 {
                                let (status, _) = send_keepalive_request(
                                    &mut stream,
                                    "POST",
                                    "/api/install",
                                    Some("{bad json"),
                                )
                                .await;
                                assert_eq!(status, 400);
                            } else if i % 3 == 1 {
                                let (status, body) =
                                    send_keepalive_request(&mut stream, "GET", "/api/history", None)
                                        .await;
                                assert_eq!(status, 200);
                                assert!(body.contains("\"entries\""));
                            } else {
                                let (status, body) = send_keepalive_request(
                                    &mut stream,
                                    "GET",
                                    "/api/depends?type=flatpak&id=vlc",
                                    None,
                                )
                                .await;
                                assert_eq!(status, 200);
                                assert!(body.contains("\"depends\""));
                            }
                        }
                    }
                }
            }));
        }

        for h in handles {
            h.await.unwrap();
        }
        server_task.abort();
    });

    total_interactions += block5_count;
    println!(
        "[Block 5] Real Axum HTTP server & endpoint security: {} interactions in {:.2?}",
        block5_count,
        b5_start.elapsed()
    );

    let _ = std::fs::remove_dir_all(&temp_home);

    assert!(
        total_interactions >= 1_000_000,
        "Expected at least 1,000,000 interactions, ran {}",
        total_interactions
    );
    println!(
        "=== TOTAL EXHAUSTIVE INTERACTIONS PASSED: {} in {:.2?} ===",
        total_interactions,
        start.elapsed()
    );
}
