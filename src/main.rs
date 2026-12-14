mod gateway;

#[tokio::main]
async fn main() -> std::io::Result<()> {
    gateway::run().await
}
