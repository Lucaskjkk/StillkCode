#[tokio::main]
async fn main() -> anyhow::Result<()> {
    stillk_server::serve_cli().await
}
