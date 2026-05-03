#[tokio::main]
async fn main() {
    if let Err(err) = issue_tracker::run().await {
        eprintln!("error: {err:#}");
        std::process::exit(1);
    }
}
