use super::*;

fn peer(account: &str) -> Login {
    Login::new(account.into()).unwrap()
}
fn add(from: &Login, to: &mut Login) {
    let grant = from.grant(&to.device(), &to.public()).unwrap();
    to.joining = Some(Pair {
        seed: random().unwrap(),
        inviter: from.public(),
    });
    to.unwrap(from.epoch(), grant["envelope"].as_str().unwrap())
        .unwrap();
    to.joining = None;
    assert_eq!(
        to.proof(&to.device(), &to.public()).unwrap(),
        grant["proof"]
    );
}

#[test]
fn any_peer_can_enroll_and_rekey_without_the_creator() {
    let account = hash("test");
    let mut first = peer(&account);
    first.roots.push(random().unwrap());
    let mut second = peer(&account);
    let mut third = peer(&account);
    add(&first, &mut second);
    add(&second, &mut third);
    let old = first.seal().unwrap().encrypt("key/Gemini", b"old").unwrap();
    second.roots.push(random().unwrap());
    let envelope = second.wrap(&third.device(), &third.public()).unwrap();
    assert!(first.unwrap(1, &envelope).is_err());
    third.unwrap(1, &envelope).unwrap();
    let new = third.seal().unwrap().encrypt("key/Gemini", b"new").unwrap();
    assert!(first.seal().unwrap().decrypt("key/Gemini", &new).is_err());
    assert_eq!(
        second.seal().unwrap().decrypt("key/Gemini", &new).unwrap(),
        b"new"
    );
    assert_eq!(
        Seal(&account, &third.roots[0])
            .decrypt("key/Gemini", &old)
            .unwrap(),
        b"old"
    );
    assert!(
        third
            .unwrap(0, &first.wrap(&third.device(), &third.public()).unwrap())
            .is_err()
    );
}
#[test]
fn altered_purpose_ciphertext_grant_and_recipient_fail_closed() {
    let mut owner = peer(&hash("test"));
    owner.roots.push(random().unwrap());
    let mut guest = peer(&owner.id);
    let mut bytes = owner
        .seal()
        .unwrap()
        .encrypt("key/Gemini", b"fixture")
        .unwrap();
    assert!(
        owner
            .seal()
            .unwrap()
            .decrypt("key/OpenRouter", &bytes)
            .is_err()
    );
    bytes[12] ^= 1;
    assert!(owner.seal().unwrap().decrypt("key/Gemini", &bytes).is_err());
    let mut grant = decode(&owner.wrap(&guest.device(), &guest.public()).unwrap()).unwrap();
    grant[45] ^= 1;
    assert!(guest.unwrap(0, &encode(grant)).is_err());
    let alternate = peer(&owner.id);
    assert!(
        guest
            .unwrap(
                0,
                &owner.wrap(&guest.device(), &alternate.public()).unwrap()
            )
            .is_err()
    );
    assert!(owner.wrap(&guest.device(), &"0".repeat(64)).is_err());
    assert!(guest.roots.is_empty());
}
#[test]
fn fingerprint_binds_both_public_keys_and_the_claimant() {
    let id = hash("account");
    let mut pair = Pair {
        seed: random().unwrap(),
        inviter: hash("one"),
    };
    let claim = hash("claim");
    let key = hash("two");
    let fp = pair.fingerprint(&id, &claim, &key);
    assert_ne!(fp, pair.fingerprint(&id, &hash("other"), &key));
    assert_ne!(fp, pair.fingerprint(&id, &claim, &hash("other")));
    pair.inviter = hash("other");
    assert_ne!(fp, pair.fingerprint(&id, &claim, &key));
}
