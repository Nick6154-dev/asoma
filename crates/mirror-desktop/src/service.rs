//! The Wi-Fi server and the offers waiting for the window.

use std::error::Error;
use std::io;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use mirror_net::{BindError, ServerConfig, ShutdownTrigger, TcpServer};
use mirror_web::{Access, Offer, Page, Refusal, Tls};
use tokio::runtime::Handle;
use tokio::sync::{mpsc, oneshot};
use tracing::{info, warn};

/// Fixed, so the address that Safari remembers keeps working.
const PORT: u16 = 47800;
/// A browser opens a few connections at once.
const MAX_CONNECTIONS: usize = 16;
const DRAIN_TIMEOUT: Duration = Duration::from_secs(1);

type Reply = oneshot::Sender<Result<String, Refusal>>;

#[derive(Debug)]
pub struct Service {
    pub access: Arc<Access>,
    pub port: u16,
    /// Empty if only this computer serves the page.
    pub page: String,
    runtime: Handle,
    waiting: Mutex<Option<Offer>>,
    answering: Mutex<Option<Reply>>,
    /// Dropping it stops the server.
    _running: ShutdownTrigger,
}

impl Service {
    pub fn start(
        settings: Option<&Path>,
        public_page: String,
    ) -> Result<(Self, mpsc::Receiver<Offer>), Box<dyn Error>> {
        // Without a network the address is unknown, but one may appear later.
        let address = mirror_web::local_address().unwrap_or(std::net::Ipv4Addr::LOCALHOST);
        let tls = Tls::load_or_create(settings, address)?;
        let access = Arc::new(Access::new()?);
        let (sender, offers) = mpsc::channel(1);
        let page = Page::new(tls, access.clone(), sender);

        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let handle = runtime.handle().clone();
        let server = runtime.block_on(async { bind() })?;
        let port = server.local_addr()?.port();
        info!(%address, port, "listening");

        let (running, shutdown) = mirror_net::shutdown_channel();
        thread::Builder::new()
            .name("server".into())
            .spawn(move || runtime.block_on(server.run(page, shutdown)))?;
        let service = Self {
            access,
            port,
            page: public_page,
            runtime: handle,
            waiting: Mutex::default(),
            answering: Mutex::default(),
            _running: running,
        };
        Ok((service, offers))
    }

    pub fn runtime(&self) -> Handle {
        self.runtime.clone()
    }

    /// Keeps the newest offer. The sender of an older one is told to retry.
    pub fn keep(&self, offer: Offer) {
        replace(&self.waiting, Some(offer));
    }

    /// Hands the waiting offer to the window, which must answer or refuse it.
    pub fn take(&self) -> Option<String> {
        let offer = replace(&self.waiting, None)?;
        replace(&self.answering, Some(offer.reply));
        Some(offer.sdp)
    }

    pub fn reply(&self, answer: Result<String, Refusal>) {
        if let Some(reply) = replace(&self.answering, None)
            && reply.send(answer).is_err()
        {
            warn!("the device stopped waiting for the answer");
        }
    }
}

fn replace<T>(slot: &Mutex<Option<T>>, value: Option<T>) -> Option<T> {
    let mut slot = slot.lock().unwrap_or_else(PoisonError::into_inner);
    std::mem::replace(&mut *slot, value)
}

fn bind() -> Result<TcpServer, BindError> {
    let config = ServerConfig {
        port: PORT,
        max_connections: MAX_CONNECTIONS,
        drain_timeout: DRAIN_TIMEOUT,
    };
    TcpServer::bind(config.clone()).or_else(|error| {
        warn!(%error, "using another port");
        TcpServer::bind(ServerConfig { port: 0, ..config })
    })
}

/// Address of the sharing page, or `None` without a network.
pub fn address(port: u16) -> io::Result<String> {
    Ok(format!("{}:{port}", mirror_web::local_address()?))
}
