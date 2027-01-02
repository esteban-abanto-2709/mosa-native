mod cards;
mod edit;
mod picture;
mod project;
mod read;
mod server;

use std::path::PathBuf;

use rmcp::ServiceExt;
use rmcp::transport::stdio;

use crate::server::Server;

pub fn run(folder: PathBuf, app: PathBuf) -> Result<(), String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?;
    let served = runtime.block_on(async {
        let service = Server::new(folder, app).serve(stdio()).await;
        let service = service.map_err(|error| error.to_string())?;
        service.waiting().await.map_err(|error| error.to_string())
    });
    runtime.shutdown_background();
    served.map(|_| ())
}
