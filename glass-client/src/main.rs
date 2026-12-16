use std::time::Duration;

use glass_client::app::GlassClient;
use glass_client::config::Config;
use glass_client::net;
use glass_client::poll::{spawn_poller, EndpointUrls};
use glass_client::state::SharedState;
use rust_glass::{run, Options};
use tracing_subscriber::EnvFilter;

fn main() -> Result<(), String> {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .with_writer(std::io::stderr)
        .try_init();

    let config =
        Config::from_env_and_args().map_err(|error| format!("configuration error: {error}"))?;

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .map_err(|error| format!("failed to start async runtime: {error}"))?;

    let shared = SharedState::new();
    let client = net::build_client()?;
    let urls = EndpointUrls::new(config.plane_stats_url.clone(), config.tar1090_url.clone());
    let poller = {
        let _guard = runtime.enter();
        spawn_poller(shared.clone(), client, urls, config.poll.clone())
    };

    let options = Options {
        title: "glass-client".into(),
        size: (1180.0, 780.0),
        min_size: (720.0, 480.0),
        ..Options::default()
    };
    let app = GlassClient::new(shared, config.reduce_motion, config.reduce_transparency)
        .with_tar1090_url(config.tar1090_url.as_str());
    let result = run(options, app);
    poller.abort();
    runtime.shutdown_timeout(Duration::from_millis(250));
    result
}
