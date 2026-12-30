//! The Wi-Fi path: Safari captures the screen and sends it with WebRTC.
//!
//! This crate serves the page the iPad opens and carries one message each way:
//! the offer of the iPad and the answer of the viewer. The video never passes
//! through here; it goes straight from the iPad to the viewer.

mod access;
mod certificate;
mod sdp;
mod server;

use std::io;
use std::net::{IpAddr, Ipv4Addr, UdpSocket};

pub use access::Access;
pub use certificate::{Tls, TlsError};
pub use server::{Offer, Page, Refusal};

/// Address of this computer on the network that leads to the router.
///
/// Computers often have several addresses (VPN, virtual machines). Connecting
/// a UDP socket makes Windows choose one and sends nothing.
pub fn local_address() -> io::Result<Ipv4Addr> {
    // Reserved for documentation (RFC 5737): it belongs to nobody.
    const ELSEWHERE: (Ipv4Addr, u16) = (Ipv4Addr::new(192, 0, 2, 1), 9);
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
    socket.connect(ELSEWHERE)?;
    match socket.local_addr()?.ip() {
        IpAddr::V4(address) if !address.is_loopback() && !address.is_unspecified() => Ok(address),
        _ => Err(io::ErrorKind::NetworkUnreachable.into()),
    }
}
