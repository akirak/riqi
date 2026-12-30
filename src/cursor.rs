use anyhow::{Context, Result, bail};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use hmac::{Hmac, KeyInit, Mac};
use sha2::{Digest, Sha256};

type HmacSha256 = Hmac<Sha256>;

pub const MAX_TOTAL_CANDIDATES: usize = 1000;

pub struct CursorCodec {
    secret: [u8; 32],
}

impl CursorCodec {
    pub fn new(secret: [u8; 32]) -> Self {
        Self { secret }
    }

    pub fn hash_request(parts: &[&str]) -> [u8; 32] {
        let mut hasher = Sha256::new();
        for part in parts {
            hasher.update((part.len() as u64).to_le_bytes());
            hasher.update(part.as_bytes());
        }
        hasher.finalize().into()
    }

    pub fn encode(&self, offset: usize, request_hash: &[u8; 32]) -> String {
        let mut payload = Vec::with_capacity(41);
        payload.push(1u8);
        payload.extend_from_slice(&(offset as u64).to_le_bytes());
        payload.extend_from_slice(request_hash);

        let mut mac = HmacSha256::new_from_slice(&self.secret).expect("HMAC accepts any key size");
        mac.update(&payload);
        let tag = mac.finalize().into_bytes();

        let mut full = payload;
        full.extend_from_slice(&tag);
        URL_SAFE_NO_PAD.encode(full)
    }

    pub fn decode(&self, token: &str, expected_hash: &[u8; 32]) -> Result<usize> {
        let bytes = URL_SAFE_NO_PAD
            .decode(token)
            .context("invalid cursor encoding")?;
        if bytes.len() != 1 + 8 + 32 + 32 || bytes[0] != 1 {
            bail!("invalid cursor format");
        }
        let (payload, tag) = bytes.split_at(41);

        let mut mac = HmacSha256::new_from_slice(&self.secret).expect("HMAC accepts any key size");
        mac.update(payload);
        mac.verify_slice(tag).context("cursor signature mismatch")?;

        let mut offset_bytes = [0u8; 8];
        offset_bytes.copy_from_slice(&payload[1..9]);
        let offset = u64::from_le_bytes(offset_bytes);
        if payload[9..41] != *expected_hash {
            bail!("cursor does not match this request");
        }
        let offset = usize::try_from(offset).context("cursor offset out of range")?;
        if offset == 0 || offset >= MAX_TOTAL_CANDIDATES {
            bail!("cursor offset out of range");
        }
        Ok(offset)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_and_binds_request_hash() {
        let codec = CursorCodec::new([7u8; 32]);
        let hash = CursorCodec::hash_request(&["ctx", "かき", "ja-Hira", "ja", "", ""]);
        let token = codec.encode(10, &hash);
        assert_eq!(codec.decode(&token, &hash).unwrap(), 10);

        let other_hash = CursorCodec::hash_request(&["ctx", "かき", "ja-Hira", "ja", "", "x"]);
        assert!(codec.decode(&token, &other_hash).is_err());
    }

    #[test]
    fn rejects_tampered_or_malformed_tokens() {
        let codec = CursorCodec::new([7u8; 32]);
        let hash = CursorCodec::hash_request(&["ctx", "body"]);
        let token = codec.encode(10, &hash);
        let mut tampered = token.into_bytes();
        tampered[0] = if tampered[0] == b'A' { b'B' } else { b'A' };
        assert!(
            codec
                .decode(&String::from_utf8(tampered).unwrap(), &hash)
                .is_err()
        );
        assert!(codec.decode("not-a-cursor", &hash).is_err());

        let other_key = CursorCodec::new([8u8; 32]);
        let token = other_key.encode(10, &hash);
        assert!(codec.decode(&token, &hash).is_err());
    }

    #[test]
    fn rejects_offset_zero_and_cap() {
        let codec = CursorCodec::new([7u8; 32]);
        let hash = [1u8; 32];
        assert!(codec.decode(&codec.encode(0, &hash), &hash).is_err());
        assert!(
            codec
                .decode(&codec.encode(MAX_TOTAL_CANDIDATES, &hash), &hash)
                .is_err()
        );
    }
}
