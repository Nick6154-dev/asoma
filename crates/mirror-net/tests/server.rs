#![allow(clippy::unwrap_used, clippy::panic)]

use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::time::{Duration, Instant};

use mirror_net::{
    BindError, Connection, ConnectionHandler, ServerConfig, Shutdown, ShutdownTrigger, TcpServer,
    shutdown_channel,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::task::JoinHandle;
use tokio::time::timeout;

const PATIENCE: Duration = Duration::from_secs(5);

/// First byte selects what the handler does; `e` echoes until the peer closes.
#[derive(Clone)]
struct Script;

impl ConnectionHandler for Script {
    async fn handle(&self, mut c: Connection) -> io::Result<()> {
        match c.stream.read_u8().await? {
            b'e' => loop {
                let mut byte = [0];
                tokio::select! {
                    () = c.shutdown.wait() => {
                        c.stream.write_all(b"bye").await?;
                        return Ok(());
                    }
                    n = c.stream.read(&mut byte) => {
                        if n? == 0 {
                            return Ok(());
                        }
                        c.stream.write_all(&byte).await?;
                    }
                }
            },
            b'i' => c.stream.write_all(c.peer.ip().to_string().as_bytes()).await,
            b'p' => panic!("requested by the test"),
            b'x' => Err(io::Error::other("requested by the test")),
            // Ignores shutdown on purpose.
            _ => std::future::pending().await,
        }
    }
}

struct Running {
    port: u16,
    trigger: ShutdownTrigger,
    task: JoinHandle<()>,
}

fn config(port: u16) -> ServerConfig {
    ServerConfig {
        port,
        max_connections: 2,
        drain_timeout: Duration::from_millis(300),
    }
}

fn start() -> Running {
    let server = TcpServer::bind(config(0)).unwrap();
    let port = server.local_addr().unwrap().port();
    let (trigger, shutdown): (_, Shutdown) = shutdown_channel();
    let task = tokio::spawn(server.run(Script, shutdown));
    Running {
        port,
        trigger,
        task,
    }
}

async fn connect(ip: impl Into<IpAddr>, port: u16) -> TcpStream {
    let address = SocketAddr::new(ip.into(), port);
    timeout(PATIENCE, TcpStream::connect(address))
        .await
        .unwrap()
        .unwrap()
}

async fn open(port: u16, first: &[u8]) -> TcpStream {
    let mut stream = connect(Ipv4Addr::LOCALHOST, port).await;
    stream.write_all(first).await.unwrap();
    stream
}

async fn echoes(stream: &mut TcpStream) -> bool {
    let exchange = async {
        stream.write_all(b"z").await?;
        stream.read_u8().await
    };
    matches!(timeout(PATIENCE, exchange).await.unwrap(), Ok(b'z'))
}

/// The server closed the socket: either a clean end or a reset.
async fn is_closed(stream: &mut TcpStream) -> bool {
    matches!(
        timeout(PATIENCE, stream.read(&mut [0; 8])).await.unwrap(),
        Ok(0) | Err(_)
    )
}

#[tokio::test]
async fn serves_ipv4_and_ipv6_on_one_port() {
    let server = start();
    for (ip, seen) in [
        (IpAddr::from(Ipv4Addr::LOCALHOST), "127.0.0.1"),
        (IpAddr::from(Ipv6Addr::LOCALHOST), "::1"),
    ] {
        let mut stream = connect(ip, server.port).await;
        stream.write_all(b"i").await.unwrap();
        let mut reply = String::new();
        timeout(PATIENCE, stream.read_to_string(&mut reply))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(reply, seen);
    }
}

#[tokio::test]
async fn refuses_above_the_limit_and_frees_the_slot() {
    let server = start();
    let mut first = open(server.port, b"e").await;
    let mut second = open(server.port, b"e").await;
    assert!(echoes(&mut first).await && echoes(&mut second).await);

    let mut third = connect(Ipv4Addr::LOCALHOST, server.port).await;
    assert!(is_closed(&mut third).await);
    assert!(
        echoes(&mut first).await,
        "existing connections must survive"
    );

    drop(second);
    // The slot is released asynchronously, so allow a few attempts.
    let deadline = Instant::now() + PATIENCE;
    loop {
        let mut again = connect(Ipv4Addr::LOCALHOST, server.port).await;
        if again.write_all(b"e").await.is_ok() && echoes(&mut again).await {
            break;
        }
        assert!(Instant::now() < deadline, "the slot was never released");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test]
async fn a_failing_handler_does_not_affect_the_server() {
    let server = start();
    for script in [b"p", b"x", b"p", b"x", b"p"] {
        assert!(is_closed(&mut open(server.port, script).await).await);
    }
    let mut stream = open(server.port, b"e").await;
    assert!(echoes(&mut stream).await);
}

#[tokio::test]
async fn shutdown_lets_handlers_finish() {
    let server = start();
    let mut stream = open(server.port, b"e").await;
    assert!(echoes(&mut stream).await);

    server.trigger.trigger();

    timeout(PATIENCE, server.task).await.unwrap().unwrap();
    let mut rest = String::new();
    stream.read_to_string(&mut rest).await.unwrap();
    assert_eq!(rest, "bye");
    let address = (Ipv4Addr::LOCALHOST, server.port);
    let refused = timeout(PATIENCE, TcpStream::connect(address))
        .await
        .unwrap();
    assert!(refused.is_err(), "the port must be released");
}

#[tokio::test]
async fn shutdown_cancels_handlers_that_ignore_it() {
    let server = start();
    let mut stuck = open(server.port, b"s").await;
    let mut witness = open(server.port, b"e").await;
    assert!(echoes(&mut witness).await);

    let begin = Instant::now();
    server.trigger.trigger();
    timeout(PATIENCE, server.task).await.unwrap().unwrap();

    assert!(begin.elapsed() >= Duration::from_millis(250));
    assert!(begin.elapsed() < Duration::from_secs(2));
    assert!(is_closed(&mut stuck).await);
}

#[tokio::test]
async fn dropping_the_trigger_also_stops_the_server() {
    let server = start();
    drop(server.trigger);
    timeout(PATIENCE, server.task).await.unwrap().unwrap();
}

#[tokio::test]
async fn a_busy_port_is_reported_as_such() {
    let server = start();
    let result = TcpServer::bind(config(server.port));
    assert!(
        matches!(result, Err(BindError::PortInUse(port)) if port == server.port),
        "{result:?}"
    );
}

/// Another program may already hold the port on IPv4 only, where iPads
/// usually connect. Succeeding here would hide the conflict.
#[tokio::test]
async fn an_ipv4_only_listener_counts_as_busy() {
    let other = std::net::TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0)).unwrap();
    let port = other.local_addr().unwrap().port();
    let result = TcpServer::bind(config(port));
    assert!(
        matches!(result, Err(BindError::PortInUse(p)) if p == port),
        "{result:?}"
    );
}
