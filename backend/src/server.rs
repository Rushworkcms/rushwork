//! Our own accept loop, because `axum::serve` starts no timer:
//! a client that sends its headers one byte at a time could hold a connection forever.

use std::{sync::Arc, time::Duration};

use axum::{Router, extract::ConnectInfo};
use hyper::server::conn::http1;
use hyper_util::{
    rt::{TokioIo, TokioTimer},
    server::graceful::GracefulShutdown,
    service::TowerToHyperService,
};
use tokio::{net::TcpListener, sync::Semaphore};
use tower::ServiceExt;

pub struct Limits {
    /// Also the longest a kept connection may wait for its next request.
    pub headers: Duration,
    pub connections: usize,
    /// How long open requests may finish after a stop signal.
    pub shutdown: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            headers: Duration::from_secs(10),
            connections: 1024,
            shutdown: Duration::from_secs(20),
        }
    }
}

pub async fn run(
    listener: TcpListener,
    router: Router,
    limits: Limits,
    stop: impl Future<Output = ()>,
) {
    let mut http = http1::Builder::new();
    http.timer(TokioTimer::new())
        .header_read_timeout(limits.headers)
        .max_buf_size(32 * 1024);

    let slots = Arc::new(Semaphore::new(limits.connections));
    let open = GracefulShutdown::new();
    let mut stop = std::pin::pin!(stop);

    loop {
        let accepted = async {
            // Past the limit, new connections wait in the system's queue instead of using memory here.
            let slot = slots.clone().acquire_owned().await.ok();
            (slot, listener.accept().await)
        };
        let (slot, stream, address) = tokio::select! {
            () = &mut stop => break,
            (slot, accepted) = accepted => match accepted {
                Ok((stream, address)) => (slot, stream, address),
                Err(error) => {
                    // Usually no free file handles. Waiting lets other connections close first.
                    tracing::warn!(%error, "Cannot accept a connection");
                    tokio::time::sleep(Duration::from_millis(200)).await;
                    continue;
                }
            },
        };

        let service = router
            .clone()
            .map_request(move |mut request: hyper::Request<_>| {
                request.extensions_mut().insert(ConnectInfo(address));
                request
            });
        let connection = open
            .watch(http.serve_connection(TokioIo::new(stream), TowerToHyperService::new(service)));
        tokio::spawn(async move {
            // Clients drop connections all the time, so an error here is not worth a log line.
            let _ = connection.await;
            drop(slot);
        });
    }

    drop(listener);
    tracing::info!("Stopping. Open requests can finish");
    if tokio::time::timeout(limits.shutdown, open.shutdown())
        .await
        .is_err()
    {
        tracing::warn!("Some requests did not finish in time");
    }
}
