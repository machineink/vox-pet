//! `vox-pet [--listen ADDR] [--db FILE] (--issuer URL [--resource URL] | --dev-auth) [--openapi]`
//!
//! * `--listen` (default `127.0.0.1:7710`)
//! * `--db` SQLite file (default `vox-pet.db`)
//! * `--issuer` vox.directory's URL; callers bring its access tokens
//! * `--resource` this API's resource URL, the tokens' audience (default `https://vox.pet/v1`)
//! * `--dev-auth` trust the `X-Dev-User` header instead. Only on a loopback address.
//! * `--openapi` print the OpenAPI document and exit.

use std::net::SocketAddr;

use utoipa::OpenApi;
use vox_pet::auth::Directory;
use vox_pet::{ApiDoc, Auth, State, router, system_clock};

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    let flag = |k: &str| args.iter().any(|a| a == k);
    let arg = |k: &str| {
        args.iter()
            .position(|a| a == k)
            .and_then(|i| args.get(i + 1).cloned())
    };

    if flag("--openapi") {
        println!(
            "{}",
            ApiDoc::openapi()
                .to_pretty_json()
                .expect("the OpenAPI document serializes")
        );
        return;
    }

    let listen: SocketAddr = arg("--listen")
        .unwrap_or_else(|| "127.0.0.1:7710".into())
        .parse()
        .unwrap_or_else(|e| fail(&format!("--listen: {e}")));
    let auth = if flag("--dev-auth") {
        if !listen.ip().is_loopback() {
            fail("--dev-auth trusts a header anyone can send; it only runs on a loopback address");
        }
        Auth::Dev
    } else {
        let issuer = arg("--issuer").unwrap_or_else(|| {
            fail("--issuer <vox.directory URL> is needed (or --dev-auth on loopback)")
        });
        if !(issuer.starts_with("https://") || issuer.starts_with("http://127.0.0.1")) {
            fail("--issuer must be an https URL");
        }
        let resource = arg("--resource").unwrap_or_else(|| "https://vox.pet/v1".into());
        Auth::Directory(std::sync::Arc::new(Directory::new(&issuer, &resource)))
    };
    let db = arg("--db").unwrap_or_else(|| "vox-pet.db".into());
    let state = State::open(&db, system_clock(), auth.clone())
        .unwrap_or_else(|e| fail(&format!("{db}: {e}")));

    // Reminders are written to the log until push-service keys are configured.
    tokio::spawn(vox_pet::reminders::run(
        state.clone(),
        vox_pet::reminders::LogNotifier,
    ));

    let listener = tokio::net::TcpListener::bind(listen)
        .await
        .unwrap_or_else(|e| fail(&format!("{listen}: {e}")));
    eprintln!("vox-pet: listening on http://{listen} ({auth:?} auth, db {db})");
    axum::serve(listener, router(state))
        .with_graceful_shutdown(stop_signal())
        .await
        .unwrap_or_else(|e| fail(&e.to_string()));
}

/// Ctrl-C, or SIGTERM from a container runtime (Litestream passes it on), so
/// requests in flight finish before the process ends.
async fn stop_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let mut term =
            signal(SignalKind::terminate()).unwrap_or_else(|e| fail(&format!("SIGTERM: {e}")));
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = term.recv() => {}
        }
    }
    #[cfg(not(unix))]
    let _ = tokio::signal::ctrl_c().await;
}

fn fail(msg: &str) -> ! {
    eprintln!("vox-pet: {msg}");
    std::process::exit(2);
}
