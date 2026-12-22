//! A sign-in key joins a new device when no other device is at hand.
//!
//! It is an ordinary member of the account whose secrets the person keeps,
//! for example in a password manager. The service can't tell it from a device
//! and never sees it. Each device that signs in gets its own identity, so any
//! device can still remove any other, and removing the key ends its use.
use crate::{CODE, Key, Login, Pair, Post, Result, State, crypto::*, settings::SIGN_IN};
use serde_json::json;

pub(crate) const PREFIX: &str = "CANTRIPKEY1.";
const EXISTS: &str = "Remove the current sign-in key before creating another.";

fn parse(text: &str) -> Result<Login> {
    let parts = text.split('.').collect::<Vec<_>>();
    let ["CANTRIPKEY1", id, token, private] = parts.as_slice() else {
        return Err(CODE);
    };
    let secret = |part: &str| -> Result<Key> {
        let bytes = decode(part).map_err(|_| CODE)?;
        bytes.try_into().map_err(|_| CODE)
    };
    let mut key = Login::new(id.to_string()).map_err(|_| CODE)?;
    key.token = hex::encode(secret(token)?);
    key.private = secret(private)?;
    Ok(key)
}

/// Invite and approve in one step. Both identities are held here, so there
/// are no two screens to compare.
fn enroll(post: &Post, member: &Login, guest: &mut Login) -> Result<State> {
    let pair = Pair {
        seed: random()?,
        inviter: member.public(),
    };
    let challenge = hash(&pair.challenge(&member.id));
    member.call(post, "pair", json!({"tokenHash":challenge}))?;
    guest.joining = Some(pair);
    let (id, public) = (guest.device(), guest.public());
    guest.call(post, "join", json!({"tokenHash":id,"publicKey":public}))?;
    member.call(post, "approve", member.grant(&id, &public)?)?;
    guest.refresh(post)?.ok_or(crate::BAD)
}

pub(crate) fn sign_in(post: &Post, text: &str) -> Result<(Login, State)> {
    let mut key = parse(text)?;
    key.refresh(post)?;
    let mut device = Login::new(key.id.clone())?;
    let mut state = enroll(post, &key, &mut device)?;
    // Read the account's document now, so the first list names the key.
    device.publish(post, &mut state, None)?;
    Ok((device, state))
}

impl Login {
    /// The current key's identity, while it is still a member.
    pub(crate) fn signin(&self) -> Option<String> {
        let id = self.setting(SIGN_IN)?.as_str()?;
        self.devices.iter().find(|d| *d == id).cloned()
    }

    pub(crate) fn create_signin(&mut self, post: &Post, state: &mut State) -> Result<String> {
        // Learn of a key made on another device before adding one.
        self.publish(post, state, None)?;
        if self.signin().is_some() {
            return Err(EXISTS);
        }
        let mut key = Login::new(self.id.clone())?;
        // Name it before it exists, so no device ever lists it as a stranger.
        self.stamp(SIGN_IN, json!(key.device()));
        self.publish(post, state, None)?;
        self.inviting = None;
        enroll(post, self, &mut key)?;
        let token: Key = hex::decode(&key.token)
            .ok()
            .and_then(|bytes| bytes.try_into().ok())
            .ok_or(crate::BAD)?;
        Ok(format!(
            "{PREFIX}{}.{}.{}",
            key.id,
            encode(token),
            encode(key.private)
        ))
    }
}
