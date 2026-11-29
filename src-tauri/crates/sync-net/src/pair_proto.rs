//! Interactive LAN pairing protocol over iroh QUIC (`posthaste/pair/1`).
//!
//! Both computers exchange their display name, direct addresses, and a fresh
//! 16-byte random nonce over an iroh-authenticated QUIC stream, then derive the
//! same 6-digit Short Authentication String (SAS) from both `EndpointId`s and
//! nonces. Neither computer saves the other as a paired peer until both users
//! explicitly confirm the 6-digit code matches.

use iroh::endpoint::{Connection, RecvStream, SendStream};
use serde::{Deserialize, Serialize};

use crate::pairing::{hex_decode, hex_encode};
use crate::NetError;

pub const PAIR_ALPN: &[u8] = b"posthaste/pair/1";
const MAX_PAIR_FRAME_BYTES: usize = 8192;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PairMsg {
    Hello {
        name: String,
        nonce: String,
        addrs: Vec<String>,
    },
    Decision {
        accepted: bool,
    },
}

/// Result of the initial `Hello` exchange before user confirmation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairHandshake {
    pub remote_id: String,
    pub remote_name: String,
    pub remote_addrs: Vec<String>,
    pub sas_code: String,
}

/// One iroh-authenticated QUIC stream running the interactive pairing protocol.
pub struct PairStream {
    remote_id: String,
    conn: Connection,
    send: SendStream,
    recv: RecvStream,
}

impl PairStream {
    pub(crate) fn new(
        remote_id: String,
        conn: Connection,
        send: SendStream,
        recv: RecvStream,
    ) -> Self {
        Self {
            remote_id,
            conn,
            send,
            recv,
        }
    }

    pub fn remote_id(&self) -> &str {
        &self.remote_id
    }

    pub async fn send(&mut self, msg: &PairMsg) -> Result<(), NetError> {
        let body = serde_json::to_vec(msg).map_err(|e| NetError::Protocol(e.to_string()))?;
        if body.len() > MAX_PAIR_FRAME_BYTES {
            return Err(NetError::Protocol("pairing frame too large".into()));
        }
        let len = (body.len() as u32).to_be_bytes();
        self.send
            .write_all(&len)
            .await
            .map_err(|e| NetError::Io(e.to_string()))?;
        self.send
            .write_all(&body)
            .await
            .map_err(|e| NetError::Io(e.to_string()))?;
        Ok(())
    }

    pub async fn recv(&mut self) -> Result<Option<PairMsg>, NetError> {
        let mut len_buf = [0u8; 4];
        match self.recv.read_exact(&mut len_buf).await {
            Ok(()) => {}
            Err(iroh::endpoint::ReadExactError::FinishedEarly(0)) => return Ok(None),
            Err(e) => return Err(NetError::Io(e.to_string())),
        }
        let len = u32::from_be_bytes(len_buf) as usize;
        if len == 0 || len > MAX_PAIR_FRAME_BYTES {
            return Err(NetError::Protocol("invalid pairing frame length".into()));
        }
        let mut body = vec![0u8; len];
        self.recv
            .read_exact(&mut body)
            .await
            .map_err(|e| NetError::Io(e.to_string()))?;
        let msg: PairMsg =
            serde_json::from_slice(&body).map_err(|e| NetError::Protocol(e.to_string()))?;
        Ok(Some(msg))
    }

    /// Runs the `Hello` exchange and derives the shared 6-digit SAS code.
    pub async fn handshake(
        &mut self,
        local_id: &str,
        local_name: &str,
        local_addrs: &[String],
        local_nonce: [u8; 16],
    ) -> Result<PairHandshake, NetError> {
        self.send(&PairMsg::Hello {
            name: local_name.to_string(),
            nonce: hex_encode(&local_nonce),
            addrs: local_addrs.to_vec(),
        })
        .await?;

        let Some(PairMsg::Hello {
            name,
            nonce: remote_nonce_hex,
            addrs,
        }) = self.recv().await?
        else {
            return Err(NetError::Pairing(
                "The other computer cancelled pairing.".into(),
            ));
        };

        let remote_nonce = hex_decode(remote_nonce_hex.trim())
            .filter(|b| b.len() == 16)
            .ok_or_else(|| NetError::Protocol("invalid pairing nonce".into()))?;

        let sas_code = derive_sas_code(local_id, &local_nonce, &self.remote_id, &remote_nonce);
        let remote_name = {
            let trimmed = name.trim();
            if trimmed.is_empty() {
                "Other computer".to_string()
            } else {
                trimmed.chars().take(64).collect()
            }
        };

        Ok(PairHandshake {
            remote_id: self.remote_id.clone(),
            remote_name,
            remote_addrs: addrs,
            sas_code,
        })
    }

    /// Sends our local decision and awaits the remote's decision.
    /// Returns `Ok(true)` only when both sides accepted.
    pub async fn exchange_decision(&mut self, local_accepted: bool) -> Result<bool, NetError> {
        self.send(&PairMsg::Decision {
            accepted: local_accepted,
        })
        .await?;
        if !local_accepted {
            return Ok(false);
        }
        match self.recv().await? {
            Some(PairMsg::Decision { accepted }) => Ok(accepted),
            _ => Ok(false),
        }
    }

    pub async fn finish_and_close(mut self) {
        let _ = self.send.finish();
        let _ = tokio::time::timeout(std::time::Duration::from_secs(2), self.send.stopped()).await;
        self.conn.close(0u32.into(), b"done");
    }
}

/// Derives a symmetric 6-digit verification code (`"482 910"`) from both
/// authenticated `EndpointId`s and fresh random nonces.
pub fn derive_sas_code(id_a: &str, nonce_a: &[u8], id_b: &str, nonce_b: &[u8]) -> String {
    let ((first_id, first_nonce), (second_id, second_nonce)) = if (id_a, nonce_a) <= (id_b, nonce_b)
    {
        ((id_a, nonce_a), (id_b, nonce_b))
    } else {
        ((id_b, nonce_b), (id_a, nonce_a))
    };

    let mut input = Vec::with_capacity(
        20 + first_id.len() + first_nonce.len() + second_id.len() + second_nonce.len(),
    );
    input.extend_from_slice(b"posthaste-sas-v1\0");
    input.extend_from_slice(first_id.as_bytes());
    input.push(0);
    input.extend_from_slice(first_nonce);
    input.push(0);
    input.extend_from_slice(second_id.as_bytes());
    input.push(0);
    input.extend_from_slice(second_nonce);

    let digest = sha256(&input);
    let num = u32::from_be_bytes([digest[0], digest[1], digest[2], digest[3]]) % 1_000_000;
    format!("{:03} {:03}", num / 1000, num % 1000)
}

/// Pure FIPS 180-4 SHA-256 (avoids adding an external crypto dependency).
fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = data.to_vec();
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in padded.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }

        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_matches_nist_abc_vector() {
        let digest = sha256(b"abc");
        assert_eq!(
            hex_encode(&digest),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn sas_code_is_symmetric_and_formatted() {
        let a = "device-alpha";
        let b = "device-beta";
        let na = [1u8; 16];
        let nb = [2u8; 16];

        let code_ab = derive_sas_code(a, &na, b, &nb);
        let code_ba = derive_sas_code(b, &nb, a, &na);
        assert_eq!(code_ab, code_ba);
        assert_eq!(code_ab.len(), 7);
        assert_eq!(&code_ab[3..4], " ");

        // Changing a single byte changes the derived code.
        let mut nb_diff = nb;
        nb_diff[0] ^= 1;
        assert_ne!(code_ab, derive_sas_code(a, &na, b, &nb_diff));
    }
}
