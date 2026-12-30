//! What the iPad can request: the page and one exchange of descriptions.

use std::io;
use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use http_body_util::{BodyExt, Full, Limited};
use hyper::body::{Body, Bytes};
use hyper::header::{self, HeaderValue};
use hyper::service::service_fn;
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::{TokioIo, TokioTimer};
use mirror_net::{Connection, ConnectionHandler};
use tokio::io::AsyncWriteExt;
use tokio::net::TcpStream;
use tokio::sync::{mpsc, oneshot};
use tokio::time;
use tracing::{debug, info};

use crate::{Access, Tls, sdp};

const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
/// Also closes connections that stay idle this long.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);
/// Includes opening the window, if it was closed.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(20);
/// The offers of a browser take from 2 to 8 KiB.
const MAX_OFFER_BYTES: usize = 64 * 1024;
const BUFFER_BYTES: usize = 16 * 1024;
/// First byte of every TLS connection.
const TLS_HANDSHAKE: u8 = 0x16;
const SCRIPT: &str = "text/javascript; charset=utf-8";
const CODE_HEADER: &str = "x-code";
const CONTENT_POLICY: &str = "default-src 'none'; script-src 'self'; style-src 'self'; \
    connect-src 'self'; img-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

/// A sender that wants to share its screen.
#[derive(Debug)]
pub struct Offer {
    pub sdp: String,
    pub reply: oneshot::Sender<Result<String, Refusal>>,
}

/// The viewer could not prepare an answer.
#[derive(Debug, Clone, Copy)]
pub struct Refusal;

/// Serves the page. Every connection shares the same access code.
#[derive(Debug, Clone)]
pub struct Page {
    tls: Tls,
    access: Arc<Access>,
    offers: mpsc::Sender<Offer>,
}

impl Page {
    pub fn new(tls: Tls, access: Arc<Access>, offers: mpsc::Sender<Offer>) -> Self {
        Self {
            tls,
            access,
            offers,
        }
    }

    async fn answer<B>(
        &self,
        request: Request<B>,
        peer: IpAddr,
        own: IpAddr,
    ) -> Response<Full<Bytes>>
    where
        B: Body,
        B::Error: Into<Box<dyn std::error::Error + Send + Sync>>,
    {
        let (content_type, body): (_, &'static str) = match (request.method(), request.uri().path())
        {
            (&Method::GET, "/") => (
                "text/html; charset=utf-8",
                include_str!("../page/index.html"),
            ),
            (&Method::GET, "/page.css") => {
                ("text/css; charset=utf-8", include_str!("../page/page.css"))
            }
            (&Method::GET, "/page.js") => (SCRIPT, include_str!("../page/page.js")),
            (&Method::GET, "/secret.js") => (SCRIPT, include_str!("../page/secret.js")),
            (&Method::GET, "/text.js") => (SCRIPT, include_str!("../page/text.js")),
            (&Method::GET, "/icon.svg") => ("image/svg+xml", include_str!("../page/icon.svg")),
            (&Method::POST, "/offer") => {
                return match self.negotiate(request, peer, own).await {
                    Ok(sdp) => respond(StatusCode::OK, "application/sdp", sdp),
                    Err(status) => respond(status, "text/plain", ""),
                };
            }
            _ => return respond(StatusCode::NOT_FOUND, "text/plain", ""),
        };
        respond(StatusCode::OK, content_type, body)
    }

    async fn negotiate<B>(
        &self,
        request: Request<B>,
        peer: IpAddr,
        own: IpAddr,
    ) -> Result<String, StatusCode>
    where
        B: Body,
        B::Error: Into<Box<dyn std::error::Error + Send + Sync>>,
    {
        let code = request.headers().get(CODE_HEADER);
        if !code
            .and_then(|code| code.to_str().ok())
            .is_some_and(|code| self.access.accepts(code))
        {
            info!(%peer, "wrong code");
            return Err(StatusCode::FORBIDDEN);
        }

        let body = Limited::new(request.into_body(), MAX_OFFER_BYTES).collect();
        let body = time::timeout(REQUEST_TIMEOUT, body)
            .await
            .map_err(|_| StatusCode::REQUEST_TIMEOUT)?
            .map_err(|_| StatusCode::PAYLOAD_TOO_LARGE)?
            .to_bytes();
        let offer = std::str::from_utf8(&body)
            .ok()
            .filter(|offer| offer.starts_with("v=0"))
            .ok_or(StatusCode::BAD_REQUEST)?;

        let (reply, answer) = oneshot::channel();
        let offer = Offer {
            sdp: sdp::reveal(offer, peer),
            reply,
        };
        info!(%peer, hides_address = offer.sdp.as_bytes() != body.as_ref(), "a device wants to share its screen");
        self.offers
            .try_send(offer)
            .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        match time::timeout(ANSWER_TIMEOUT, answer).await {
            Ok(Ok(Ok(answer))) => Ok(sdp::reveal(&answer, own)),
            Ok(Ok(Err(Refusal))) => Err(StatusCode::NOT_ACCEPTABLE),
            // Replaced by a newer offer, or the viewer did not react.
            Ok(Err(_)) | Err(_) => Err(StatusCode::SERVICE_UNAVAILABLE),
        }
    }
}

impl ConnectionHandler for Page {
    async fn handle(&self, connection: Connection) -> io::Result<()> {
        let Connection {
            mut stream,
            peer,
            mut shutdown,
        } = connection;
        let own = stream.local_addr()?;
        let mut first = [0];
        time::timeout(HANDSHAKE_TIMEOUT, stream.peek(&mut first)).await??;
        if first[0] != TLS_HANDSHAKE {
            return redirect(&mut stream, own.ip().to_canonical(), own.port()).await;
        }
        let stream = time::timeout(HANDSHAKE_TIMEOUT, self.tls.0.accept(stream)).await??;

        let service = service_fn(|request| async move {
            let response = self
                .answer(request, peer.ip(), own.ip().to_canonical())
                .await;
            Ok::<_, std::convert::Infallible>(response)
        });
        let mut http = hyper::server::conn::http1::Builder::new();
        http.timer(TokioTimer::new())
            .header_read_timeout(REQUEST_TIMEOUT)
            .max_buf_size(BUFFER_BYTES);
        let serving = http.serve_connection(TokioIo::new(stream), service);
        tokio::pin!(serving);
        let ended = tokio::select! {
            ended = serving.as_mut() => ended,
            () = shutdown.wait() => {
                serving.as_mut().graceful_shutdown();
                serving.await
            }
        };
        // Browsers drop idle connections without ceremony.
        if let Err(error) = ended {
            debug!(%peer, %error, "HTTP connection ended early");
        }
        Ok(())
    }
}

/// Someone typed the address without `https://`.
async fn redirect(stream: &mut TcpStream, own: IpAddr, port: u16) -> io::Result<()> {
    let response = format!(
        "HTTP/1.1 307 Temporary Redirect\r\nLocation: https://{own}:{port}/\r\n\
         Content-Length: 0\r\nConnection: close\r\n\r\n"
    );
    let exchange = async {
        // Closing with unread data would discard the response.
        stream.readable().await?;
        let _ = stream.try_read(&mut [0; 4096])?;
        stream.write_all(response.as_bytes()).await?;
        stream.shutdown().await
    };
    time::timeout(HANDSHAKE_TIMEOUT, exchange).await?
}

fn respond(
    status: StatusCode,
    content_type: &'static str,
    body: impl Into<Bytes>,
) -> Response<Full<Bytes>> {
    let mut response = Response::new(Full::new(body.into()));
    *response.status_mut() = status;
    let headers = response.headers_mut();
    for (name, value) in [
        (header::CONTENT_TYPE, content_type),
        (header::CACHE_CONTROL, "no-store"),
        (header::CONTENT_SECURITY_POLICY, CONTENT_POLICY),
        (header::REFERRER_POLICY, "no-referrer"),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
    ] {
        headers.insert(name, HeaderValue::from_static(value));
    }
    response
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use std::net::Ipv4Addr;

    const PEER: IpAddr = IpAddr::V4(Ipv4Addr::new(192, 168, 0, 20));
    const OWN: IpAddr = IpAddr::V4(Ipv4Addr::new(192, 168, 0, 7));

    fn page() -> (Page, mpsc::Receiver<Offer>) {
        let (sender, offers) = mpsc::channel(1);
        let tls = Tls::load_or_create(None, Ipv4Addr::LOCALHOST).unwrap();
        (
            Page::new(tls, Arc::new(Access::new().unwrap()), sender),
            offers,
        )
    }

    fn offer(code: &str, body: impl Into<Bytes>) -> Request<Full<Bytes>> {
        Request::post("/offer")
            .header(CODE_HEADER, code)
            .body(Full::new(body.into()))
            .unwrap()
    }

    #[tokio::test]
    async fn offer_and_answer_carry_real_addresses() {
        let (page, mut offers) = page();
        let request = offer(
            &page.access.code(),
            "v=0\r\na=candidate:1 1 udp 1 a.local 5 typ host\r\n",
        );
        let viewer = async {
            let offer = offers.recv().await.unwrap();
            assert!(offer.sdp.contains(" 192.168.0.20 5 "));
            let answer = "v=0\r\na=candidate:1 1 udp 1 b.local 6 typ host\r\n";
            offer.reply.send(Ok(answer.into())).unwrap();
        };
        let (response, ()) = tokio::join!(page.answer(request, PEER, OWN), viewer);
        assert_eq!(response.status(), StatusCode::OK);
        let body = response.into_body().collect().await.unwrap().to_bytes();
        assert!(body.windows(15).any(|part| part == b" 192.168.0.7 6 "));
    }

    #[tokio::test]
    async fn bad_requests_never_reach_the_viewer() {
        let (page, mut offers) = page();
        let code = page.access.code();
        let large = vec![b'v'; MAX_OFFER_BYTES + 1];
        let cases = [
            (offer("WRONG2", "v=0"), StatusCode::FORBIDDEN),
            (offer(&code, large), StatusCode::PAYLOAD_TOO_LARGE),
            (offer(&code, "hello"), StatusCode::BAD_REQUEST),
            (offer(&code, vec![0xff; 8]), StatusCode::BAD_REQUEST),
        ];
        for (request, expected) in cases {
            assert_eq!(page.answer(request, PEER, OWN).await.status(), expected);
        }
        assert!(offers.try_recv().is_err());
    }

    #[tokio::test]
    async fn a_viewer_that_gives_up_ends_the_request() {
        let (page, mut offers) = page();
        for refuse in [true, false] {
            let request = offer(&page.access.code(), "v=0");
            let viewer = async {
                let offer = offers.recv().await.unwrap();
                if refuse {
                    offer.reply.send(Err(Refusal)).unwrap();
                }
            };
            let (response, ()) = tokio::join!(page.answer(request, PEER, OWN), viewer);
            assert!(!response.status().is_success());
        }
    }

    #[tokio::test]
    async fn only_the_page_is_served() {
        let (page, _offers) = page();
        for (path, status) in [
            ("/", StatusCode::OK),
            ("/page.js", StatusCode::OK),
            ("/secret.js", StatusCode::OK),
            ("/text.js", StatusCode::OK),
            ("/icon.svg", StatusCode::OK),
            ("/_headers", StatusCode::NOT_FOUND),
            ("/page.css", StatusCode::OK),
            ("/offer", StatusCode::NOT_FOUND),
            ("/../Cargo.toml", StatusCode::NOT_FOUND),
        ] {
            let request = Request::get(path).body(Full::<Bytes>::default()).unwrap();
            let response = page.answer(request, PEER, OWN).await;
            assert_eq!(response.status(), status, "{path}");
            assert!(
                response
                    .headers()
                    .contains_key(header::CONTENT_SECURITY_POLICY)
            );
        }
    }
}
