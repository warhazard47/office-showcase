use sc_server::{build_lan_web_router, AppState, WebAuthConfig};
use std::io::ErrorKind;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, ToSocketAddrs, UdpSocket};
use std::path::PathBuf;

fn resolve_first_existing(env_key: &str, candidates: &[&str]) -> PathBuf {
    if let Ok(v) = std::env::var(env_key) {
        let p = PathBuf::from(v);
        if p.exists() {
            return p;
        }
    }
    for c in candidates {
        let p = PathBuf::from(c);
        if p.exists() {
            return p;
        }
    }
    PathBuf::from(candidates[0])
}

fn detect_hostname() -> Option<String> {
    for key in ["COMPUTERNAME", "HOSTNAME"] {
        if let Ok(val) = std::env::var(key) {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    let output = std::process::Command::new("hostname").output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

fn detect_primary_lan_ip() -> Option<Ipv4Addr> {
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("8.8.8.8:80").ok()?;
    match sock.local_addr().ok()?.ip() {
        IpAddr::V4(ip) if !ip.is_loopback() && !ip.is_unspecified() => Some(ip),
        _ => None,
    }
}

fn detect_all_local_ipv4s(hostname: &str, port: u16) -> Vec<Ipv4Addr> {
    let mut ips: Vec<Ipv4Addr> = match (hostname, port).to_socket_addrs() {
        Ok(addrs) => addrs
            .filter_map(|sa| match sa.ip() {
                IpAddr::V4(ip)
                    if !ip.is_loopback() && !ip.is_unspecified() && !ip.is_link_local() =>
                {
                    Some(ip)
                }
                _ => None,
            })
            .collect(),
        Err(_) => Vec::new(),
    };
    ips.sort();
    ips.dedup();
    ips
}

#[tokio::main]
async fn main() {
    let data_dir = resolve_first_existing("SC_DATA_DIR", &["data", "../../data"]);
    let dist_dir = resolve_first_existing(
        "SC_DIST_DIR",
        &[
            "crates/sc-app/dist",
            "../sc-app/dist",
            concat!(env!("CARGO_MANIFEST_DIR"), "/../sc-app/dist"),
        ],
    );
    let lite_dir = resolve_first_existing(
        "SC_LITE_DIR",
        &[
            "crates/sc-app/lite",
            "../sc-app/lite",
            concat!(env!("CARGO_MANIFEST_DIR"), "/../sc-app/lite"),
        ],
    );
    let login_html_path = resolve_first_existing(
        "SC_LOGIN_HTML",
        &[
            "crates/sc-app/login.html",
            "../sc-app/login.html",
            concat!(env!("CARGO_MANIFEST_DIR"), "/../sc-app/login.html"),
        ],
    );
    let credentials_path = resolve_first_existing(
        "SC_CREDENTIALS_PATH",
        &[
            "credentials.json",
            "../../credentials.json",
            concat!(env!("CARGO_MANIFEST_DIR"), "/../../credentials.json"),
        ],
    );
    let secret = std::env::var("SC_SIGNING_SECRET")
        .unwrap_or_else(|_| "dev-platform-signing-secret-2026".to_string());
    let listen_str = std::env::var("SC_LISTEN_ADDR").unwrap_or_else(|_| "0.0.0.0:8080".to_string());
    let addr: SocketAddr = listen_str.parse().expect("valid SC_LISTEN_ADDR");

    let state = AppState::new(data_dir, secret.into_bytes());
    let app = build_lan_web_router(
        state,
        WebAuthConfig {
            dist_dir: dist_dir.clone(),
            lite_dir: lite_dir.clone(),
            login_html_path: login_html_path.clone(),
            credentials_path: credentials_path.clone(),
        },
    );

    let listener = match tokio::net::TcpListener::bind(addr).await {
        Ok(l) => l,
        Err(e) if e.kind() == ErrorKind::AddrInUse => {
            eprintln!("Gagal menjalankan server: port {} sudah dipakai ({}).", addr, e);
            eprintln!("Hentikan proses lama dengan: Stop-Process -Name sc-server -Force");
            eprintln!("Atau gunakan port lain lewat: $env:SC_LISTEN_ADDR=\"0.0.0.0:8090\"");
            std::process::exit(1);
        }
        Err(e) => {
            eprintln!("Gagal bind ke {}: {}", addr, e);
            std::process::exit(1);
        }
    };

    let bound_addr = listener.local_addr().unwrap_or(addr);
    let port = bound_addr.port();
    let mut dual_stack_v6 = false;
    if bound_addr.ip().is_unspecified() && bound_addr.is_ipv4() {
        let v6_addr = SocketAddr::from((Ipv6Addr::UNSPECIFIED, port));
        if let Ok(v6_listener) = tokio::net::TcpListener::bind(v6_addr).await {
            let app_v6 = app.clone();
            tokio::spawn(async move {
                let _ = axum::serve(v6_listener, app_v6).await;
            });
            dual_stack_v6 = true;
        }
    }

    println!("sc-server LAN Showcase aktif di http://{}", bound_addr);
    if dual_stack_v6 {
        println!("  Dual-stack : IPv4 + IPv6 ([::]:{}) aktif untuk mDNS .local", port);
    }
    if bound_addr.ip().is_unspecified() {
        println!("  Local      : http://127.0.0.1:{}/", port);
        let hostname = detect_hostname();
        if let Some(ref host) = hostname {
            println!(
                "  mDNS (LAN) : http://{}.local:{}/ (tetap sama walau IP DHCP berubah)",
                host, port
            );
        }
        let primary_ip = detect_primary_lan_ip();
        if let Some(ip) = primary_ip {
            println!("  LAN Utama  : http://{}:{}/", ip, port);
        }
        if let Some(ref host) = hostname {
            for ip in detect_all_local_ipv4s(host, port) {
                if Some(ip) != primary_ip {
                    println!("  LAN Lainnya: http://{}:{}/", ip, port);
                }
            }
        }
    } else {
        println!("  Akses      : http://{}/", bound_addr);
    }
    println!("  dist_dir        : {}", dist_dir.display());
    println!("  login_html      : {}", login_html_path.display());
    println!("  credentials.json: {}", credentials_path.display());

    if let Err(e) = axum::serve(listener, app).await {
        eprintln!("Server berhenti karena error: {}", e);
        std::process::exit(1);
    }
}
