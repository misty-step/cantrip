//! CryptoKit-compatible content framing. Device keys never leave their vault.
//! Bind a grant to the account, epoch, device token digest and both public keys.
use crate::{BAD, Login, Result};
use aes_gcm::{
    Aes256Gcm, KeyInit,
    aead::{Aead, Payload},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use hkdf::Hkdf;
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};
use x25519_dalek::{PublicKey, StaticSecret};

pub type Key = [u8; 32];
pub fn random() -> Result<Key> {
    let mut k = [0; 32];
    getrandom::fill(&mut k).map_err(|_| "Randomness unavailable.")?;
    Ok(k)
}
pub fn hash(s: &str) -> String {
    hex::encode(Sha256::digest(s.as_bytes()))
}
pub fn parse(s: &str) -> Result<Key> {
    hex::decode(s)
        .ok()
        .and_then(|b| b.try_into().ok())
        .ok_or(BAD)
}
pub fn encode(v: impl AsRef<[u8]>) -> String {
    STANDARD.encode(v)
}
pub fn decode(v: &str) -> Result<Vec<u8>> {
    STANDARD.decode(v).map_err(|_| BAD)
}
pub struct Seal<'a>(pub &'a str, pub &'a Key);
impl Seal<'_> {
    pub fn key(&self, domain: &str) -> Key {
        let mut k = [0; 32];
        Hkdf::<Sha256>::new(Some(self.0.as_bytes()), self.1)
            .expand(format!("cantrip/v1/{domain}").as_bytes(), &mut k)
            .expect("fixed size");
        k
    }
    pub fn tag(&self, bytes: &[u8]) -> String {
        let mut mac =
            <Hmac<Sha256> as Mac>::new_from_slice(&self.key("names")).expect("fixed size");
        mac.update(bytes);
        hex::encode(mac.finalize().into_bytes())
    }
    pub fn encrypt(&self, purpose: &str, bytes: &[u8]) -> Result<Vec<u8>> {
        let nonce = random()?;
        let mut out = nonce[..12].to_vec();
        let body = Aes256Gcm::new(&self.key("content").into())
            .encrypt(
                out.as_slice().into(),
                Payload {
                    msg: bytes,
                    aad: format!("{}/{purpose}", self.0).as_bytes(),
                },
            )
            .map_err(|_| BAD)?;
        out.extend(body);
        Ok(out)
    }
    pub fn decrypt(&self, purpose: &str, v: &[u8]) -> Result<Vec<u8>> {
        let (nonce, body) = v.split_at_checked(12).ok_or(BAD)?;
        Aes256Gcm::new(&self.key("content").into())
            .decrypt(
                nonce.into(),
                Payload {
                    msg: body,
                    aad: format!("{}/{purpose}", self.0).as_bytes(),
                },
            )
            .map_err(|_| BAD)
    }
}
impl Login {
    pub fn public(&self) -> String {
        hex::encode(PublicKey::from(&StaticSecret::from(self.private)).as_bytes())
    }
    fn shared(&self, other: &str) -> Result<Key> {
        let secret =
            StaticSecret::from(self.private).diffie_hellman(&PublicKey::from(parse(other)?));
        if !secret.was_contributory() {
            return Err(BAD);
        }
        Ok(secret.to_bytes())
    }
    pub fn proof(&self, id: &str, public: &str) -> Result<String> {
        let key = self.seal()?.key("device-proof");
        Ok(Seal(&self.id, &key).tag(format!("{id}/{public}").as_bytes()))
    }
    pub fn wrap(&self, id: &str, public: &str) -> Result<String> {
        let mut envelope = parse(&self.public())?.to_vec();
        let purpose = format!("grant/{}/{id}/{}/{public}", self.epoch(), self.public());
        envelope
            .extend(Seal(&self.id, &self.shared(public)?).encrypt(&purpose, &self.roots.concat())?);
        Ok(encode(envelope))
    }
    pub fn unwrap(&mut self, epoch: usize, envelope: &str) -> Result<()> {
        let raw = decode(envelope)?;
        let (sender, body) = raw.split_at_checked(32).ok_or(BAD)?;
        let sender = hex::encode(sender);
        if let Some(pair) = &self.joining
            && pair.inviter != sender
        {
            return Err(BAD);
        }
        let purpose = format!("grant/{epoch}/{}/{sender}/{}", self.device(), self.public());
        let keys = Seal(&self.id, &self.shared(&sender)?).decrypt(&purpose, body)?;
        if keys.len() / 32 != epoch.saturating_add(1)
            || keys.len() % 32 != 0
            || !keys.starts_with(&self.roots.concat())
        {
            return Err(BAD);
        }
        self.roots = keys.as_chunks::<32>().0.to_vec();
        Ok(())
    }
}
