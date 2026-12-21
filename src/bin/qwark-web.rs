//! Development/test harness: serves the same embedded UI and JSON/SSE API over
//! loopback HTTP so Playwright can drive it in a regular browser. The shipped
//! `qwark.exe` desktop app does not listen on any port; it talks to the router
//! in-process through Tauri IPC (see `src/main.rs`).

use std::net::IpAddr;
use std::path::PathBuf;

use anyhow::Context;
use clap::Parser;
use tracing_subscriber::EnvFilter;

use qwark::config::{AppPaths, Endpoints, socket_addr};
use qwark::state::AppState;
use qwark::{scheduler, secrets};

#[derive(Debug, Parser)]
#[command(
    name = "qwark",
    version,
    about = "Qwark — a local-first desktop companion"
)]
struct Cli {
    /// Address to bind. Defaults to loopback; the API has no password, so only
    /// expose it on another interface if you trust your network.
    #[arg(long, env = "QWARK_HOST", default_value = "127.0.0.1")]
    host: IpAddr,

    /// TCP port for the local UI and API.
    #[arg(long, env = "QWARK_PORT", default_value_t = 7842)]
    port: u16,

    /// Directory for the SQLite database and local state. Defaults to
    /// %LOCALAPPDATA%\QwarkRS (or $QWARK_RS_DATA_DIR).
    #[arg(long, env = "QWARK_RS_DATA_DIR")]
    data_dir: Option<PathBuf>,

    /// Do not open the default browser after the server starts.
    #[arg(long)]
    no_open: bool,
}

fn init_tracing() {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("qwark=info,tower_http=warn"));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false)
        .try_init();
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
    tracing::info!("shutdown requested");
}

#[tokio::main]
async fn main() {
    init_tracing();
    if let Err(err) = run().await {
        tracing::error!(error = ?err, "Qwark could not start");
        eprintln!("Qwark could not start: {err:#}");
        std::process::exit(1);
    }
}

async fn run() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let paths = AppPaths::resolve(cli.data_dir.as_deref());
    let endpoints = Endpoints::from_env();
    let secret_store = secrets::from_env();
    let state = AppState::production(paths.clone(), secret_store, endpoints)
        .with_context(|| format!("could not open local data in {}", paths.data_dir.display()))?;

    let addr = socket_addr(cli.host, cli.port);
    if !cli.host.is_loopback() {
        tracing::warn!(
            %addr,
            "binding a non-loopback address: anyone who can reach this port can use the assistant"
        );
    }
    let listener = tokio::net::TcpListener::bind(addr).await.with_context(|| {
        format!(
            "could not bind {addr}; is port {} already in use?",
            cli.port
        )
    })?;
    let local_addr = listener.local_addr().unwrap_or(addr);
    let url = format!("http://127.0.0.1:{}/", local_addr.port());

    tracing::info!(
        url = %url,
        data_dir = %paths.data_dir.display(),
        database = %paths.db_path.display(),
        secrets = state.secrets.backend(),
        "Qwark is ready"
    );

    if !cli.no_open {
        let open_url = url.clone();
        if let Err(err) = open::that_detached(&open_url) {
            tracing::warn!(error = %err, "could not open the default browser; open the URL manually");
        }
    }

    let app = qwark::router(state.clone());
    let scheduler_task = scheduler::spawn(state);
    let result = axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await;
    scheduler_task.abort();
    result.context("HTTP server stopped unexpectedly")?;
    Ok(())
}
