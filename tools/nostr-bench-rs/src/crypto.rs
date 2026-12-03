use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine as _;
use secp256k1::schnorr::Signature;
use secp256k1::{Keypair, Message, SecretKey, XOnlyPublicKey, SECP256K1};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

#[derive(Clone, Debug)]
pub struct Signer {
    pub keypair: Keypair,
    pub pk: [u8; 32],
    pub pk_hex: String,
}

#[derive(Clone, Debug)]
pub struct SignedEvent {
    pub id: [u8; 32],
    pub id_hex: String,
    pub pk: [u8; 32],
    pub pk_hex: String,
    pub created_at: u64,
    pub kind: u16,
    pub tags: Vec<Vec<String>>,
    pub content: String,
    pub sig_hex: String,
    pub raw_json: String,
}

impl Signer {
    pub fn derive(seed: u64, domain: &str, idx: u64) -> Self {
        for attempt in 0u8..=255 {
            let mut h = Sha256::new();
            h.update(b"nostr-bench-v3\0");
            h.update(seed.to_le_bytes());
            h.update(domain.as_bytes());
            h.update(b"\0");
            h.update(idx.to_le_bytes());
            if attempt > 0 {
                h.update([attempt]);
            }
            let digest: [u8; 32] = h.finalize().into();
            if let Ok(sk) = SecretKey::from_slice(&digest) {
                let keypair = Keypair::from_secret_key(SECP256K1, &sk);
                let (xonly, _) = XOnlyPublicKey::from_keypair(&keypair);
                let pk = xonly.serialize();
                let pk_hex = hex::encode(pk);
                return Self {
                    keypair,
                    pk,
                    pk_hex,
                };
            }
        }
        unreachable!("secp256k1 key derivation exhausted");
    }

    pub fn sign(
        &self,
        created_at: u64,
        kind: u16,
        tags: Vec<Vec<String>>,
        content: &str,
    ) -> SignedEvent {
        let canonical = serde_json::to_string(&json!([
            0,
            self.pk_hex,
            created_at,
            kind,
            tags,
            content
        ]))
        .expect("canonical json serialization");
        let id: [u8; 32] = Sha256::digest(canonical.as_bytes()).into();
        let id_hex = hex::encode(id);
        let msg = Message::from_digest(id);
        let sig = SECP256K1.sign_schnorr_no_aux_rand(&msg, &self.keypair);
        let sig_hex = hex::encode(sig.as_ref());

        let ev_obj = json!({
            "id": id_hex,
            "pubkey": self.pk_hex,
            "created_at": created_at,
            "kind": kind,
            "tags": tags,
            "content": content,
            "sig": sig_hex,
        });
        let raw_json = serde_json::to_string(&ev_obj).expect("event json serialization");
        SignedEvent {
            id,
            id_hex,
            pk: self.pk,
            pk_hex: self.pk_hex.clone(),
            created_at,
            kind,
            tags,
            content: content.to_owned(),
            sig_hex,
            raw_json,
        }
    }
}

/// Flip one hex digit in `"sig":"<hex>"` inside a serialized event JSON line.
pub fn corrupt_sig_line(line: &str) -> String {
    if let Some(pos) = line.find("\"sig\":\"") {
        let idx = pos + 7;
        let bytes = line.as_bytes();
        if idx < bytes.len() {
            let flipped = if bytes[idx] == b'0' { '1' } else { '0' };
            let mut out = String::with_capacity(line.len());
            out.push_str(&line[..idx]);
            out.push(flipped);
            out.push_str(&line[idx + 1..]);
            return out;
        }
    }
    line.to_owned()
}

pub fn sign_nip42_auth(signer: &Signer, relay_url: &str, challenge: &str, now: u64) -> SignedEvent {
    signer.sign(
        now,
        22242,
        vec![
            vec!["relay".to_owned(), relay_url.to_owned()],
            vec!["challenge".to_owned(), challenge.to_owned()],
        ],
        "",
    )
}

pub fn blossom_auth_header(
    signer: &Signer,
    action: &str,
    sha256_hex: &str,
    now: u64,
) -> String {
    let ev = signer.sign(
        now,
        24242,
        vec![
            vec!["t".to_owned(), action.to_owned()],
            vec!["x".to_owned(), sha256_hex.to_owned()],
            vec!["expiration".to_owned(), (now + 3600).to_string()],
        ],
        &format!("Authorize Blossom {action}"),
    );
    format!("Nostr {}", BASE64.encode(ev.raw_json.as_bytes()))
}

pub fn verify_event_value(v: &Value) -> bool {
    let Some(id_hex) = v.get("id").and_then(Value::as_str) else {
        return false;
    };
    let Some(pk_hex) = v.get("pubkey").and_then(Value::as_str) else {
        return false;
    };
    let Some(created_at) = v.get("created_at").and_then(Value::as_u64) else {
        return false;
    };
    let Some(kind) = v.get("kind").and_then(Value::as_u64) else {
        return false;
    };
    let Some(tags) = v.get("tags").and_then(Value::as_array) else {
        return false;
    };
    let Some(content) = v.get("content").and_then(Value::as_str) else {
        return false;
    };
    let Some(sig_hex) = v.get("sig").and_then(Value::as_str) else {
        return false;
    };

    let canonical = serde_json::to_string(&json!([0, pk_hex, created_at, kind, tags, content]))
        .unwrap_or_default();
    let expected_id: [u8; 32] = Sha256::digest(canonical.as_bytes()).into();
    let Ok(id_bytes) = hex::decode(id_hex) else {
        return false;
    };
    if id_bytes.as_slice() != expected_id.as_slice() {
        return false;
    }
    let Ok(pk_arr) = <[u8; 32]>::try_from(hex::decode(pk_hex).unwrap_or_default().as_slice()) else {
        return false;
    };
    let Ok(pk) = XOnlyPublicKey::from_slice(&pk_arr) else {
        return false;
    };
    let Ok(sig_bytes) = hex::decode(sig_hex) else {
        return false;
    };
    let Ok(sig) = Signature::from_slice(&sig_bytes) else {
        return false;
    };
    SECP256K1
        .verify_schnorr(&sig, &Message::from_digest(expected_id), &pk)
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signed_event_verifies_and_corrupt_fails() {
        let s = Signer::derive(1, "author", 0);
        let ev = s.sign(1_700_000_000, 1, vec![vec!["t".into(), "nostr".into()]], "hello");
        let val: Value = serde_json::from_str(&ev.raw_json).unwrap();
        assert!(verify_event_value(&val));

        let bad = corrupt_sig_line(&ev.raw_json);
        let bad_val: Value = serde_json::from_str(&bad).unwrap();
        assert!(!verify_event_value(&bad_val));
    }
}
