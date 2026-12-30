//! Makes the network addresses inside a WebRTC description usable.

use std::borrow::Cow;
use std::net::IpAddr;

/// Replaces hidden host names with `address`.
///
/// Browsers write a random `.local` name instead of their address. Resolving
/// it needs multicast, which many Wi-Fi networks block. The address is already
/// known here: it is the one the iPad and this computer are talking through.
pub fn reveal(sdp: &str, address: IpAddr) -> String {
    let mut result = String::with_capacity(sdp.len());
    for line in sdp.split_inclusive('\n') {
        result.push_str(&reveal_line(line, address));
    }
    result
}

fn reveal_line(line: &str, address: IpAddr) -> Cow<'_, str> {
    // a=candidate:<foundation> <component> <transport> <priority> <address> …
    if !line.starts_with("a=candidate:") {
        return line.into();
    }
    match line.split(' ').nth(4) {
        Some(host) if host.ends_with(".local") => {
            line.replacen(host, &address.to_string(), 1).into()
        }
        _ => line.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_hidden_names_change() {
        let sdp = "v=0\r\ns=a.local\r\n\
            a=candidate:1 1 udp 2113937151 0a1b.local 50000 typ host\r\n\
            a=candidate:2 1 udp 2113937151 10.0.0.9 50001 typ host\r\n\
            a=candidate:broken";
        let expected = "v=0\r\ns=a.local\r\n\
            a=candidate:1 1 udp 2113937151 192.168.0.7 50000 typ host\r\n\
            a=candidate:2 1 udp 2113937151 10.0.0.9 50001 typ host\r\n\
            a=candidate:broken";
        assert_eq!(reveal(sdp, IpAddr::from([192, 168, 0, 7])), expected);
    }
}
