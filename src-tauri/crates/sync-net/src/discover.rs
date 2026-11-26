//! Local-network (LAN) multicast discovery for nearby Posthaste computers.
//!
//! Only runs while the user has Settings → Devices open with sync enabled.
//! Broadcasts a small JSON beacon on the administratively scoped IPv4 multicast
//! group `239.255.76.76:47676` containing this computer's public `EndpointId`,
//! display name, and direct IP:port addresses. Never leaves the local subnet.

use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tokio::net::UdpSocket;

use crate::NetError;

pub const MULTICAST_ADDR: Ipv4Addr = Ipv4Addr::new(239, 255, 76, 76);
pub const MULTICAST_PORT: u16 = 47676;
pub const BEACON_INTERVAL: Duration = Duration::from_secs(2);
pub const PEER_TTL: Duration = Duration::from_secs(8);
const MAX_PACKET_BYTES: usize = 1024;
const MAX_NAME_CHARS: usize = 64;

/// Beacon payload sent over LAN multicast.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Beacon {
    pub v: u8,
    pub device_id: String,
    pub name: String,
    pub addrs: Vec<String>,
}

/// One discovered computer currently visible on the local network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredPeer {
    pub device_id: String,
    pub name: String,
    pub addrs: Vec<String>,
}

impl Beacon {
    pub fn encode(&self) -> Result<Vec<u8>, NetError> {
        let bytes = serde_json::to_vec(self).map_err(|e| NetError::Protocol(e.to_string()))?;
        if bytes.len() > MAX_PACKET_BYTES {
            return Err(NetError::Protocol("discovery beacon too large".into()));
        }
        Ok(bytes)
    }

    pub fn decode(bytes: &[u8]) -> Option<Self> {
        if bytes.is_empty() || bytes.len() > MAX_PACKET_BYTES {
            return None;
        }
        let mut beacon: Self = serde_json::from_slice(bytes).ok()?;
        if beacon.v != 1 || beacon.device_id.trim().is_empty() {
            return None;
        }
        beacon.device_id = beacon.device_id.trim().to_string();
        let trimmed = beacon.name.trim();
        beacon.name = if trimmed.is_empty() {
            "Other computer".to_string()
        } else {
            trimmed.chars().take(MAX_NAME_CHARS).collect()
        };
        beacon.addrs.retain(|a| a.parse::<SocketAddr>().is_ok());
        Some(beacon)
    }
}

/// Merges a beacon's advertised addresses with the UDP packet's source IP so
/// the peer is reachable even if it advertised an unspecified or different LAN IP.
pub fn resolve_peer_addrs(beacon_addrs: &[String], src: SocketAddr) -> Vec<String> {
    let mut out = Vec::new();
    let src_ip = src.ip();
    let usable_src = !src_ip.is_unspecified() && !src_ip.is_loopback();

    for raw in beacon_addrs {
        let Ok(sock) = raw.parse::<SocketAddr>() else {
            continue;
        };
        if usable_src && sock.ip() != src_ip {
            let derived = SocketAddr::new(src_ip, sock.port()).to_string();
            if !out.contains(&derived) {
                out.push(derived);
            }
        }
        let s = sock.to_string();
        if !out.contains(&s) {
            out.push(s);
        }
    }
    out
}

#[derive(Debug, Clone)]
struct Entry {
    name: String,
    addrs: Vec<String>,
    last_seen: Instant,
}

/// Pure in-memory table of recently seen LAN peers with TTL expiry.
#[derive(Debug, Default)]
pub struct PeerTable {
    local_id: String,
    entries: HashMap<String, Entry>,
}

impl PeerTable {
    pub fn new(local_id: impl Into<String>) -> Self {
        Self {
            local_id: local_id.into(),
            entries: HashMap::new(),
        }
    }

    /// Records a received beacon. Returns `true` if the visible peer list changed.
    pub fn observe(&mut self, beacon: Beacon, src: SocketAddr, now: Instant) -> bool {
        if beacon.device_id == self.local_id {
            return false;
        }
        let addrs = resolve_peer_addrs(&beacon.addrs, src);
        let changed = match self.entries.get(&beacon.device_id) {
            Some(prev) => prev.name != beacon.name || prev.addrs != addrs,
            None => true,
        };
        self.entries.insert(
            beacon.device_id,
            Entry {
                name: beacon.name,
                addrs,
                last_seen: now,
            },
        );
        changed
    }

    /// Removes peers unseen for longer than `ttl`. Returns `true` if any expired.
    pub fn prune(&mut self, now: Instant, ttl: Duration) -> bool {
        let before = self.entries.len();
        self.entries
            .retain(|_, e| now.saturating_duration_since(e.last_seen) <= ttl);
        self.entries.len() != before
    }

    /// Looks up one discovered peer by device id.
    pub fn get(&self, device_id: &str) -> Option<DiscoveredPeer> {
        self.entries.get(device_id).map(|e| DiscoveredPeer {
            device_id: device_id.to_string(),
            name: e.name.clone(),
            addrs: e.addrs.clone(),
        })
    }

    /// All currently visible peers, sorted by name then device id.
    pub fn list(&self) -> Vec<DiscoveredPeer> {
        let mut out: Vec<DiscoveredPeer> = self
            .entries
            .iter()
            .map(|(id, e)| DiscoveredPeer {
                device_id: id.clone(),
                name: e.name.clone(),
                addrs: e.addrs.clone(),
            })
            .collect();
        out.sort_by(|a, b| a.name.cmp(&b.name).then(a.device_id.cmp(&b.device_id)));
        out
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }
}

/// Binds the LAN multicast socket and runs the announce + listen loop until
/// `stop` is set. Calls `on_change` whenever the table of nearby peers changes.
pub async fn run_discovery<F, N>(
    local_id: String,
    local_addrs: Vec<String>,
    device_name: N,
    table: Arc<Mutex<PeerTable>>,
    stop: Arc<AtomicBool>,
    on_change: F,
) -> Result<(), NetError>
where
    N: Fn() -> String + Send + Sync + 'static,
    F: Fn() + Send + Sync + 'static,
{
    let bind_addr = SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, MULTICAST_PORT);
    let socket = UdpSocket::bind(bind_addr)
        .await
        .map_err(|e| NetError::Bind(format!("discovery socket: {e}")))?;

    let _ = socket.join_multicast_v4(MULTICAST_ADDR, Ipv4Addr::UNSPECIFIED);
    let _ = socket.set_multicast_loop_v4(false);

    let target = SocketAddrV4::new(MULTICAST_ADDR, MULTICAST_PORT);
    let mut tick = tokio::time::interval(BEACON_INTERVAL);
    let mut buf = [0u8; MAX_PACKET_BYTES + 1];

    while !stop.load(Ordering::SeqCst) {
        tokio::select! {
            _ = tick.tick() => {
                if stop.load(Ordering::SeqCst) {
                    break;
                }
                let beacon = Beacon {
                    v: 1,
                    device_id: local_id.clone(),
                    name: device_name(),
                    addrs: local_addrs.clone(),
                };
                if let Ok(payload) = beacon.encode() {
                    let _ = socket.send_to(&payload, target).await;
                }
                let expired = {
                    let mut guard = table.lock().unwrap_or_else(|e| e.into_inner());
                    guard.prune(Instant::now(), PEER_TTL)
                };
                if expired {
                    on_change();
                }
            }
            recv = socket.recv_from(&mut buf) => {
                if let Ok((len, src)) = recv {
                    if let Some(beacon) = Beacon::decode(&buf[..len]) {
                        let changed = {
                            let mut guard = table.lock().unwrap_or_else(|e| e.into_inner());
                            guard.observe(beacon, src, Instant::now())
                        };
                        if changed {
                            on_change();
                        }
                    }
                }
            }
        }
    }

    let _ = socket.leave_multicast_v4(MULTICAST_ADDR, Ipv4Addr::UNSPECIFIED);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn beacon_round_trips_and_sanitizes() {
        let beacon = Beacon {
            v: 1,
            device_id: "  dev-123  ".into(),
            name: "  MacBook Pro  ".into(),
            addrs: vec!["192.168.1.10:4242".into(), "not-an-addr".into()],
        };
        let bytes = beacon.encode().unwrap();
        let decoded = Beacon::decode(&bytes).unwrap();
        assert_eq!(decoded.device_id, "dev-123");
        assert_eq!(decoded.name, "MacBook Pro");
        assert_eq!(decoded.addrs, vec!["192.168.1.10:4242"]);
    }

    #[test]
    fn beacon_rejects_unknown_version_or_empty_id() {
        let bad_v = Beacon {
            v: 2,
            device_id: "dev-1".into(),
            name: "A".into(),
            addrs: vec![],
        };
        assert!(Beacon::decode(&bad_v.encode().unwrap()).is_none());

        let empty_id = Beacon {
            v: 1,
            device_id: "   ".into(),
            name: "A".into(),
            addrs: vec![],
        };
        assert!(Beacon::decode(&empty_id.encode().unwrap()).is_none());
    }

    #[test]
    fn peer_table_ignores_self_and_expires_stale_peers() {
        let mut table = PeerTable::new("self-id");
        let t0 = Instant::now();
        let src: SocketAddr = "192.168.1.20:47676".parse().unwrap();

        // Self beacon is ignored.
        let own = Beacon {
            v: 1,
            device_id: "self-id".into(),
            name: "Mine".into(),
            addrs: vec!["192.168.1.10:5000".into()],
        };
        assert!(!table.observe(own, src, t0));
        assert!(table.list().is_empty());

        // Remote peer appears and enriches with source IP.
        let peer = Beacon {
            v: 1,
            device_id: "peer-1".into(),
            name: "Desk".into(),
            addrs: vec!["10.0.0.5:5555".into()],
        };
        assert!(table.observe(peer.clone(), src, t0));
        let listed = table.list();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].name, "Desk");
        assert!(listed[0].addrs.contains(&"192.168.1.20:5555".to_string()));
        assert!(listed[0].addrs.contains(&"10.0.0.5:5555".to_string()));

        // Re-observing the same beacon does not mark changed.
        assert!(!table.observe(peer, src, t0 + Duration::from_secs(2)));

        // Still fresh at 9s (2s + 7s <= 8s).
        assert!(!table.prune(t0 + Duration::from_secs(9), PEER_TTL));
        assert_eq!(table.list().len(), 1);

        // Expires after TTL.
        assert!(table.prune(t0 + Duration::from_secs(11), PEER_TTL));
        assert!(table.list().is_empty());
    }
}
