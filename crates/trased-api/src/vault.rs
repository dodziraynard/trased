//! Encryption at rest for what customers leave with Trased: saved profiles now,
//! credentials and mail later.
//!
//! Envelope encryption. A master key comes from the environment
//! (`TRASED_VAULT_KEY`). Each owner has a random data key, stored wrapped by the
//! master key. Every record is sealed with its owner's data key and tied to
//! where it lives, so a sealed value copied to another row does not open.

use base64::Engine;
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{Key, XChaCha20Poly1305, XNonce};
use rand::RngCore;
use sha2::{Digest, Sha256};
use sqlx::PgPool;

/// The first byte of everything sealed, so the format can change later.
const VERSION: u8 = 1;
const NONCE: usize = 24;

pub struct Vault {
    master: Key,
    /// Which master key this is: the start of its hash. Stored beside each wrapped data key.
    key_id: String,
}

impl Vault {
    /// The vault for `TRASED_VAULT_KEY`: 32 random bytes in base64. Unset or blank means no vault.
    pub fn from_env(raw: Option<&str>) -> anyhow::Result<Option<Vault>> {
        let Some(raw) = raw.map(str::trim).filter(|r| !r.is_empty()) else {
            return Ok(None);
        };
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(raw)
            .map_err(|_| {
                anyhow::anyhow!(
                    "TRASED_VAULT_KEY is not base64. Make one with: openssl rand -base64 32"
                )
            })?;
        anyhow::ensure!(
            bytes.len() == 32,
            "TRASED_VAULT_KEY must be 32 bytes ({} given). Make one with: openssl rand -base64 32",
            bytes.len()
        );
        Ok(Some(Vault::new(&bytes)))
    }

    fn new(master: &[u8]) -> Vault {
        Vault {
            master: *Key::from_slice(master),
            key_id: hex::encode(&Sha256::digest(master)[..6]),
        }
    }

    /// Seals `plaintext` for `owner`. `context` says where it will live, e.g. `profiles/<name>`.
    pub async fn seal(
        &self,
        db: &PgPool,
        owner: &str,
        context: &str,
        plaintext: &[u8],
    ) -> anyhow::Result<Vec<u8>> {
        let key = self.data_key(db, owner).await?;
        seal_with(&key, &aad(owner, context), plaintext)
    }

    /// Opens what `seal` made, for the same owner and context.
    pub async fn open(
        &self,
        db: &PgPool,
        owner: &str,
        context: &str,
        sealed: &[u8],
    ) -> anyhow::Result<Vec<u8>> {
        let key = self.data_key(db, owner).await?;
        open_with(&key, &aad(owner, context), sealed)
    }

    /// The owner's data key, made on first use.
    async fn data_key(&self, db: &PgPool, owner: &str) -> anyhow::Result<Key> {
        let wrap_aad = aad(owner, "owner-key");
        let find = || {
            sqlx::query_as::<_, (String, Vec<u8>)>(
                "SELECT key_id, wrapped FROM owner_keys WHERE owner = $1",
            )
            .bind(owner)
            .fetch_optional(db)
        };
        let row = match find().await? {
            Some(row) => row,
            None => {
                let mut fresh = [0u8; 32];
                rand::rngs::OsRng.fill_bytes(&mut fresh);
                let wrapped = seal_with(&self.master, &wrap_aad, &fresh)?;
                // Two sessions may get here together: the first insert wins and both read it back.
                sqlx::query("INSERT INTO owner_keys (owner, key_id, wrapped) VALUES ($1, $2, $3) ON CONFLICT (owner) DO NOTHING")
                    .bind(owner)
                    .bind(&self.key_id)
                    .bind(&wrapped)
                    .execute(db)
                    .await?;
                find()
                    .await?
                    .ok_or_else(|| anyhow::anyhow!("the owner's key was not stored"))?
            }
        };
        anyhow::ensure!(
            row.0 == self.key_id,
            "this owner's data was sealed with a different TRASED_VAULT_KEY"
        );
        let key = open_with(&self.master, &wrap_aad, &row.1)?;
        anyhow::ensure!(key.len() == 32, "the owner's key is damaged");
        Ok(*Key::from_slice(&key))
    }
}

fn aad(owner: &str, context: &str) -> Vec<u8> {
    format!("{owner}\u{1f}{context}").into_bytes()
}

fn seal_with(key: &Key, aad: &[u8], plaintext: &[u8]) -> anyhow::Result<Vec<u8>> {
    let mut nonce = [0u8; NONCE];
    rand::rngs::OsRng.fill_bytes(&mut nonce);
    let sealed = XChaCha20Poly1305::new(key)
        .encrypt(
            XNonce::from_slice(&nonce),
            Payload {
                msg: plaintext,
                aad,
            },
        )
        .map_err(|_| anyhow::anyhow!("could not seal"))?;
    let mut out = Vec::with_capacity(1 + NONCE + sealed.len());
    out.push(VERSION);
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&sealed);
    Ok(out)
}

fn open_with(key: &Key, aad: &[u8], sealed: &[u8]) -> anyhow::Result<Vec<u8>> {
    anyhow::ensure!(
        sealed.len() > 1 + NONCE && sealed[0] == VERSION,
        "not something this vault sealed"
    );
    let (nonce, body) = sealed[1..].split_at(NONCE);
    XChaCha20Poly1305::new(key)
        .decrypt(XNonce::from_slice(nonce), Payload { msg: body, aad })
        .map_err(|_| {
            anyhow::anyhow!(
                "could not open: wrong key, wrong place, or changed since it was sealed"
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(byte: u8) -> Key {
        *Key::from_slice(&[byte; 32])
    }

    #[test]
    fn what_is_sealed_opens_with_the_same_key_and_place() {
        let sealed = seal_with(&key(1), &aad("u1", "profiles/work"), b"cookies").unwrap();
        assert_eq!(
            open_with(&key(1), &aad("u1", "profiles/work"), &sealed).unwrap(),
            b"cookies"
        );
        assert!(
            !sealed.windows(7).any(|w| w == b"cookies"),
            "the plaintext is not in what is stored"
        );
    }

    #[test]
    fn sealing_twice_gives_different_bytes() {
        let a = seal_with(&key(1), b"x", b"same").unwrap();
        let b = seal_with(&key(1), b"x", b"same").unwrap();
        assert_ne!(a, b);
    }

    #[test]
    fn another_key_owner_or_place_does_not_open_it() {
        let sealed = seal_with(&key(1), &aad("u1", "profiles/work"), b"cookies").unwrap();
        assert!(
            open_with(&key(2), &aad("u1", "profiles/work"), &sealed).is_err(),
            "another key"
        );
        assert!(
            open_with(&key(1), &aad("u2", "profiles/work"), &sealed).is_err(),
            "another owner"
        );
        assert!(
            open_with(&key(1), &aad("u1", "profiles/home"), &sealed).is_err(),
            "another row"
        );
    }

    #[test]
    fn owner_and_context_cannot_be_shifted_into_each_other() {
        assert_ne!(aad("u1/profiles", "work"), aad("u1", "profiles/work"));
    }

    #[test]
    fn a_changed_byte_is_refused() {
        let mut sealed = seal_with(&key(1), b"x", b"cookies").unwrap();
        let last = sealed.len() - 1;
        sealed[last] ^= 1;
        assert!(open_with(&key(1), b"x", &sealed).is_err());
        assert!(open_with(&key(1), b"x", b"").is_err());
        assert!(
            open_with(&key(1), b"x", b"{\"cookies\":[]}").is_err(),
            "plain JSON is not mistaken for sealed data"
        );
    }

    #[test]
    fn the_key_from_the_environment() {
        assert!(Vault::from_env(None).unwrap().is_none());
        assert!(Vault::from_env(Some("  ")).unwrap().is_none());
        assert!(Vault::from_env(Some("not base64!")).is_err());
        assert!(Vault::from_env(Some("c2hvcnQ=")).is_err(), "too short");
        let good = base64::engine::general_purpose::STANDARD.encode([7u8; 32]);
        let vault = Vault::from_env(Some(&good)).unwrap().unwrap();
        assert_eq!(vault.key_id.len(), 12);
        assert_ne!(vault.key_id, Vault::new(&[8u8; 32]).key_id);
    }
}
