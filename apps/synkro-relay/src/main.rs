use clap::Parser;
use std::net::SocketAddr;
use synkro_network::RelayServer;

#[derive(Parser, Debug)]
#[command(
    name = "synkro-relay",
    about = "Lightweight zero-trust UDP relay for SYNKRO internet connectivity"
)]
struct Args {
    /// UDP address to bind the relay server on
    #[arg(long, default_value = "0.0.0.0:51005")]
    bind: SocketAddr,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let args = Args::parse();
    let server = RelayServer::bind(args.bind).await?;
    println!("synkro-relay listening on {}", server.local_addr()?);
    server.run().await;
    Ok(())
}
