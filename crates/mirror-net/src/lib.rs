//! Dual-stack TCP server with a fixed upper bound on resources.
//!
//! The server knows nothing about HTTP: it accepts connections, enforces
//! the limit, isolates failures and shuts down in bounded time. The protocol
//! is a [`ConnectionHandler`].

use std::future::Future;
use std::io;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};
use std::time::Duration;

use socket2::{Domain, Protocol, SockAddr, SockRef, Socket, TcpKeepalive, Type};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;
use tokio::task::{JoinError, JoinSet};
use tokio::time;
use tracing::{debug, error, info, warn};

const BACKLOG: i32 = 8;
/// Pause after a failed `accept`, so a persistent error cannot spin the CPU.
const ACCEPT_RETRY: Duration = Duration::from_millis(100);

#[derive(Debug, Clone)]
pub struct ServerConfig {
    /// `0` lets the system choose a port.
    pub port: u16,
    /// Connections above this number are closed as soon as they arrive.
    pub max_connections: usize,
    /// How long handlers may take to finish once shutdown starts.
    pub drain_timeout: Duration,
}

#[derive(Debug, thiserror::Error)]
pub enum BindError {
    #[error("TCP port {0} is already in use by another program")]
    PortInUse(u16),
    #[error("cannot listen on TCP port {port}: {source}")]
    Io { port: u16, source: io::Error },
}

/// Tells every holder that the server is stopping.
#[derive(Debug, Clone)]
pub struct Shutdown(watch::Receiver<bool>);

/// Starts the shutdown. Dropping it has the same effect.
#[derive(Debug)]
pub struct ShutdownTrigger(watch::Sender<bool>);

pub fn shutdown_channel() -> (ShutdownTrigger, Shutdown) {
    let (sender, receiver) = watch::channel(false);
    (ShutdownTrigger(sender), Shutdown(receiver))
}

impl ShutdownTrigger {
    pub fn trigger(&self) {
        self.0.send_replace(true);
    }
}

impl Shutdown {
    /// Resolves once shutdown has started. Cancel safe.
    pub async fn wait(&mut self) {
        // An error means the trigger is gone, which also counts as shutdown.
        let _ = self.0.wait_for(|stopping| *stopping).await;
    }
}

#[derive(Debug)]
pub struct Connection {
    pub stream: TcpStream,
    /// IPv4 peers appear as plain IPv4, not as `::ffff:a.b.c.d`.
    pub peer: SocketAddr,
    pub shutdown: Shutdown,
}

pub trait ConnectionHandler: Send + Sync + Clone + 'static {
    /// Owns the connection until the returned future ends. Handlers should
    /// watch `connection.shutdown`; those that do not are cancelled after
    /// [`ServerConfig::drain_timeout`].
    fn handle(&self, connection: Connection) -> impl Future<Output = io::Result<()>> + Send;
}

#[derive(Debug)]
pub struct TcpServer {
    listener: TcpListener,
    config: ServerConfig,
}

impl TcpServer {
    /// Binds the port. Must be called inside a Tokio runtime.
    pub fn bind(config: ServerConfig) -> Result<Self, BindError> {
        let port = config.port;
        let listener = listen(port).map_err(|source| match source.kind() {
            // Windows reports a port held exclusively as "access denied".
            io::ErrorKind::AddrInUse | io::ErrorKind::PermissionDenied => {
                BindError::PortInUse(port)
            }
            _ => BindError::Io { port, source },
        })?;
        Ok(Self { listener, config })
    }

    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        self.listener.local_addr()
    }

    /// Serves until `shutdown` fires, then waits for the handlers.
    pub async fn run<H: ConnectionHandler>(self, handler: H, mut shutdown: Shutdown) {
        let mut connections = JoinSet::new();
        loop {
            tokio::select! {
                () = shutdown.wait() => break,
                Some(ended) = connections.join_next() => report(ended),
                accepted = self.listener.accept() => match accepted {
                    Ok((stream, peer)) => {
                        let peer = canonical(peer);
                        if connections.len() >= self.config.max_connections {
                            warn!(%peer, limit = self.config.max_connections, "connection refused: limit reached");
                            continue;
                        }
                        if let Err(error) = configure(&stream) {
                            warn!(%peer, %error, "could not set socket options");
                        }
                        debug!(%peer, "connection accepted");
                        let connection = Connection { stream, peer, shutdown: shutdown.clone() };
                        let handler = handler.clone();
                        connections.spawn(async move {
                            match handler.handle(connection).await {
                                Ok(()) => debug!(%peer, "connection closed"),
                                Err(error) => info!(%peer, %error, "connection ended with an error"),
                            }
                        });
                    }
                    Err(error) => {
                        warn!(%error, "accept failed; retrying");
                        time::sleep(ACCEPT_RETRY).await;
                    }
                },
            }
        }

        // Stop accepting before waiting for the connections in progress.
        drop(self.listener);
        let drain = async {
            while let Some(ended) = connections.join_next().await {
                report(ended);
            }
        };
        if time::timeout(self.config.drain_timeout, drain)
            .await
            .is_err()
        {
            warn!(
                pending = connections.len(),
                "cancelling unfinished connections"
            );
            connections.shutdown().await;
        }
    }
}

fn report(ended: Result<(), JoinError>) {
    if let Err(error) = ended {
        error!(%error, "connection handler failed");
    }
}

fn canonical(peer: SocketAddr) -> SocketAddr {
    SocketAddr::new(peer.ip().to_canonical(), peer.port())
}

fn listen(port: u16) -> io::Result<TcpListener> {
    let socket = match dual_stack_socket() {
        Ok(socket) => {
            socket.bind(&SockAddr::from(SocketAddr::from((
                Ipv6Addr::UNSPECIFIED,
                port,
            ))))?;
            socket
        }
        Err(error) => {
            warn!(%error, "IPv6 is unavailable; listening on IPv4 only");
            let socket = Socket::new(Domain::IPV4, Type::STREAM, Some(Protocol::TCP))?;
            claim_port_exclusively(&socket)?;
            socket.bind(&SockAddr::from(SocketAddr::from((
                Ipv4Addr::UNSPECIFIED,
                port,
            ))))?;
            socket
        }
    };
    socket.listen(BACKLOG)?;
    socket.set_nonblocking(true)?;
    TcpListener::from_std(socket.into())
}

fn dual_stack_socket() -> io::Result<Socket> {
    let socket = Socket::new(Domain::IPV6, Type::STREAM, Some(Protocol::TCP))?;
    socket.set_only_v6(false)?;
    claim_port_exclusively(&socket)?;
    Ok(socket)
}

/// Makes `bind` fail if any other socket holds the port.
///
/// Without this, Windows lets a dual-stack socket share the port with a
/// program that listens on IPv4 only, and that program would silently get
/// every IPv4 connection. SO_REUSEADDR would make it worse, so it is not set.
#[cfg(windows)]
fn claim_port_exclusively(socket: &Socket) -> io::Result<()> {
    socket.set_exclusive_address(true)
}

#[cfg(not(windows))]
fn claim_port_exclusively(_: &Socket) -> io::Result<()> {
    Ok(())
}

fn configure(stream: &TcpStream) -> io::Result<()> {
    stream.set_nodelay(true)?;
    // A phone that leaves the network sends nothing. Without keepalive its
    // connection would hold a slot forever.
    let keepalive = TcpKeepalive::new()
        .with_time(Duration::from_secs(5))
        .with_interval(Duration::from_secs(1))
        .with_retries(5);
    SockRef::from(stream).set_tcp_keepalive(&keepalive)
}
