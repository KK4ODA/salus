//! One random key encrypts the archive. It is stored twice, wrapped once by the
//! password and once by the recovery key. Changing the password rewraps it.

use crate::fault::{Fault, Result};
use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::{
    aead::{Aead, KeyInit, Payload},
    XChaCha20Poly1305, XNonce,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zeroize::{Zeroize, Zeroizing};

pub type Key = Zeroizing<[u8; 32]>;

pub const SHORTEST_PASSWORD: usize = 12;

#[cfg(not(test))]
const MEMORY_KIB: u32 = 128 << 10;
#[cfg(test)]
const MEMORY_KIB: u32 = 64;
const ROUNDS: u32 = 3;
/// A file that asks for more than this has been tampered with.
const MOST_MEMORY_KIB: u32 = 1 << 20;
const MOST_ROUNDS: u32 = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum With<'a> {
    Password(&'a str),
    Recovery(&'a str),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Wrapped {
    memory_kib: u32,
    rounds: u32,
    salt: String,
    nonce: String,
    key: String,
}

/// Safe to store in the open.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Keyring {
    version: u32,
    /// Tells one archive's backups from another's.
    pub archive: String,
    password: Wrapped,
    recovery: Wrapped,
}

pub fn random<const N: usize>() -> [u8; N] {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).expect("the system gives random numbers");
    bytes
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Result<Vec<u8>> {
    if !text.is_ascii() || !text.len().is_multiple_of(2) {
        return Err(Fault::Invalid);
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).map_err(|_| Fault::Invalid))
        .collect()
}

fn stretch(secret: &str, salt: &[u8], memory_kib: u32, rounds: u32) -> Result<Key> {
    if memory_kib > MOST_MEMORY_KIB || rounds > MOST_ROUNDS {
        return Err(Fault::Invalid);
    }
    let params = Params::new(memory_kib, rounds, 1, Some(32)).map_err(|_| Fault::Invalid)?;
    let mut out = Key::default();
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(secret.as_bytes(), salt, &mut out[..])
        .map_err(|_| Fault::Invalid)?;
    Ok(out)
}

fn purpose(slot: &str, archive: &str) -> Vec<u8> {
    format!("salus archive key 1 {slot} {archive}").into_bytes()
}

fn wrap(key: &Key, secret: &str, slot: &str, archive: &str) -> Result<Wrapped> {
    let (salt, nonce) = (random::<16>(), random::<24>());
    let outer = stretch(secret, &salt, MEMORY_KIB, ROUNDS)?;
    let sealed = XChaCha20Poly1305::new((&*outer).into())
        .encrypt(
            XNonce::from_slice(&nonce),
            Payload {
                msg: &key[..],
                aad: &purpose(slot, archive),
            },
        )
        .map_err(|_| Fault::Invalid)?;
    Ok(Wrapped {
        memory_kib: MEMORY_KIB,
        rounds: ROUNDS,
        salt: hex(&salt),
        nonce: hex(&nonce),
        key: hex(&sealed),
    })
}

/// `None` when the secret is wrong.
fn unwrap(from: &Wrapped, secret: &str, slot: &str, archive: &str) -> Result<Option<Key>> {
    let nonce = unhex(&from.nonce)?;
    if nonce.len() != 24 {
        return Err(Fault::Invalid);
    }
    let outer = stretch(secret, &unhex(&from.salt)?, from.memory_kib, from.rounds)?;
    let opened = XChaCha20Poly1305::new((&*outer).into()).decrypt(
        XNonce::from_slice(&nonce),
        Payload {
            msg: &unhex(&from.key)?,
            aad: &purpose(slot, archive),
        },
    );
    let Ok(mut opened) = opened else {
        return Ok(None);
    };
    let mut key = Key::default();
    if opened.len() != key.len() {
        return Err(Fault::Invalid);
    }
    key.copy_from_slice(&opened);
    opened.zeroize();
    Ok(Some(key))
}

fn acceptable(password: &str) -> Result<()> {
    if password.chars().count() < SHORTEST_PASSWORD {
        return Err(Fault::ShortPassword);
    }
    Ok(())
}

impl Keyring {
    /// Returns the keyring, the archive key and the recovery key to write down.
    pub fn new(password: &str) -> Result<(Self, Key, String)> {
        acceptable(password)?;
        let key = Zeroizing::new(random::<32>());
        let archive = hex(&random::<8>());
        let recovery = new_recovery_key();
        let ring = Keyring {
            version: 1,
            password: wrap(&key, password, "password", &archive)?,
            recovery: wrap(&key, &plain(&recovery)?, "recovery", &archive)?,
            archive,
        };
        Ok((ring, key, recovery))
    }

    pub fn open(&self, with: With) -> Result<Key> {
        if self.version > 1 {
            return Err(Fault::Newer);
        }
        match with {
            With::Password(p) => {
                unwrap(&self.password, p, "password", &self.archive)?.ok_or(Fault::WrongPassword)
            }
            With::Recovery(r) => unwrap(&self.recovery, &plain(r)?, "recovery", &self.archive)?
                .ok_or(Fault::WrongRecoveryKey),
        }
    }

    pub fn set_password(&mut self, key: &Key, password: &str) -> Result<()> {
        acceptable(password)?;
        self.password = wrap(key, password, "password", &self.archive)?;
        Ok(())
    }

    /// The earlier recovery key stops working, except on older backups.
    pub fn replace_recovery_key(&mut self, key: &Key) -> Result<String> {
        let recovery = new_recovery_key();
        self.recovery = wrap(key, &plain(&recovery)?, "recovery", &self.archive)?;
        Ok(recovery)
    }
}

/// No I, L, O or U, which are easy to misread.
const LETTERS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const SECRET_LETTERS: usize = 24;

fn check_letters(secret: &str) -> String {
    Sha256::digest(format!("salus recovery {secret}"))
        .iter()
        .take(4)
        .map(|b| LETTERS[(b % 32) as usize] as char)
        .collect()
}

/// 120 random bits in 24 letters, then 4 letters that catch typing mistakes.
fn new_recovery_key() -> String {
    let secret: String = random::<SECRET_LETTERS>()
        .iter()
        .map(|b| LETTERS[(b % 32) as usize] as char)
        .collect();
    let all = format!("{secret}{}", check_letters(&secret));
    let groups: Vec<&str> = (0..all.len()).step_by(4).map(|i| &all[i..i + 4]).collect();
    groups.join("-")
}

/// The secret letters, however the person typed them.
fn plain(typed: &str) -> Result<Zeroizing<String>> {
    let all: Zeroizing<String> = Zeroizing::new(
        typed
            .chars()
            .filter(|c| !c.is_whitespace() && *c != '-')
            .map(|c| match c.to_ascii_uppercase() {
                'O' => '0',
                'I' | 'L' => '1',
                c => c,
            })
            .collect(),
    );
    if !all.is_ascii() || all.len() != SECRET_LETTERS + 4 {
        return Err(Fault::MistypedRecoveryKey);
    }
    let (secret, check) = all.split_at(SECRET_LETTERS);
    if check_letters(secret) != check {
        return Err(Fault::MistypedRecoveryKey);
    }
    Ok(Zeroizing::new(secret.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PASSWORD: &str = "made up password";

    #[test]
    fn password_and_recovery_key_open_the_same_key() {
        let (ring, key, recovery) = Keyring::new(PASSWORD).unwrap();
        assert_eq!(*ring.open(With::Password(PASSWORD)).unwrap(), *key);
        assert_eq!(*ring.open(With::Recovery(&recovery)).unwrap(), *key);
        let sloppy = recovery
            .to_lowercase()
            .replace('-', " ")
            .replace('0', "o")
            .replace('1', "l");
        assert_eq!(*ring.open(With::Recovery(&sloppy)).unwrap(), *key);
        assert_eq!(
            ring.open(With::Password("made up passwore")),
            Err(Fault::WrongPassword)
        );
        let (_, _, other) = Keyring::new(PASSWORD).unwrap();
        assert_eq!(
            ring.open(With::Recovery(&other)),
            Err(Fault::WrongRecoveryKey)
        );
    }

    #[test]
    fn a_typing_mistake_is_not_reported_as_a_wrong_key() {
        let (ring, _, recovery) = Keyring::new(PASSWORD).unwrap();
        let first = recovery.chars().next().unwrap();
        let wrong = format!("{}{}", if first == 'A' { 'B' } else { 'A' }, &recovery[1..]);
        assert_eq!(
            ring.open(With::Recovery(&wrong)),
            Err(Fault::MistypedRecoveryKey)
        );
        assert_eq!(
            ring.open(With::Recovery("ABCD")),
            Err(Fault::MistypedRecoveryKey)
        );
    }

    #[test]
    fn changing_a_secret_ends_the_old_one() {
        let (mut ring, key, recovery) = Keyring::new(PASSWORD).unwrap();
        ring.set_password(&key, "another password").unwrap();
        assert_eq!(
            ring.open(With::Password(PASSWORD)),
            Err(Fault::WrongPassword)
        );
        assert_eq!(
            *ring.open(With::Password("another password")).unwrap(),
            *key
        );
        let next = ring.replace_recovery_key(&key).unwrap();
        assert_eq!(
            ring.open(With::Recovery(&recovery)),
            Err(Fault::WrongRecoveryKey)
        );
        assert_eq!(*ring.open(With::Recovery(&next)).unwrap(), *key);
        assert_eq!(ring.set_password(&key, "short"), Err(Fault::ShortPassword));
    }

    #[test]
    fn the_file_holds_no_secret_and_resists_tampering() {
        let (ring, key, recovery) = Keyring::new(PASSWORD).unwrap();
        let text = serde_json::to_string(&ring).unwrap();
        for secret in [
            PASSWORD,
            &recovery,
            &plain(&recovery).unwrap(),
            &hex(&key[..]),
        ] {
            assert!(!text.contains(secret));
        }
        let mut greedy = ring.clone();
        greedy.password.memory_kib = u32::MAX;
        assert_eq!(greedy.open(With::Password(PASSWORD)), Err(Fault::Invalid));
        let mut moved = ring.clone();
        moved.archive = "0000000000000000".into();
        assert_eq!(
            moved.open(With::Password(PASSWORD)),
            Err(Fault::WrongPassword)
        );
    }
}
