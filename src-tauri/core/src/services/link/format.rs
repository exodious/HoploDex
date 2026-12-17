//! A changes file's bytes and its cryptography, exactly as 041 spec.md
//! "Changes file layout" sets them out:
//!
//! `preamble (14) | header | signature (64) | database`
//!
//! The header is the only thing read before the writer's signature is checked.
//! All numbers are unsigned and big-endian.

use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use hpke::{
    Deserializable, Kem, OpModeR, OpModeS, Serializable, aead::ChaCha20Poly1305, kdf::HkdfSha256,
    kem::X25519HkdfSha256,
};
use sha2::{Digest, Sha256};

pub const MAGIC: &[u8; 8] = b"HOPLOCHG";
pub const VERSION: u16 = 1;
pub const PREAMBLE: usize = 14;
pub const SIGNATURE: usize = 64;
/// The longest header read (041 FR-013): it is read before its signature can be
/// checked. About 139,000 waiting files in one key supplement fill it.
pub const HEADER_MAX: u64 = 16 * 1024 * 1024;
/// Most key replacements a header carries; more is damage, refused before any
/// signature is checked (041 FR-038, the owner's decision, 2026-12-17).
pub const REPLACEMENTS_MAX: usize = 64;

/// A file key or a secret key.
pub type Key = [u8; 32];
/// A link, copy or file identifier.
pub type Id = [u8; 16];

pub fn id_text(id: &Id) -> String {
    id.iter().map(|b| format!("{b:02x}")).collect()
}

/// The 16 bytes 32 lowercase hex digits stand for.
pub fn id_bytes(text: &str) -> Option<Id> {
    let hex = text.len() == 32 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    hex.then(|| u128::from_str_radix(text, 16).ok()).flatten().map(u128::to_be_bytes)
}

pub fn random<const N: usize>() -> Result<[u8; N], getrandom::Error> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes)?;
    Ok(bytes)
}

pub fn sha256(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

// -- Keys ---------------------------------------------------------------------

/// A new signing key pair: the secret and the public half.
pub fn new_sign_keys() -> Result<(Key, Key), getrandom::Error> {
    let secret: Key = random()?;
    Ok((secret, SigningKey::from_bytes(&secret).verifying_key().to_bytes()))
}

/// A new receiving key pair: the secret and the public half.
pub fn new_receive_keys() -> Result<(Key, Key), getrandom::Error> {
    let seed: Key = random()?;
    let (secret, public) = X25519HkdfSha256::derive_keypair(&seed);
    Ok((secret.to_bytes().into(), public.to_bytes().into()))
}

pub fn receive_public(secret: &[u8]) -> Option<Key> {
    let secret = <X25519HkdfSha256 as Kem>::PrivateKey::from_bytes(secret).ok()?;
    Some(X25519HkdfSha256::sk_to_pk(&secret).to_bytes().into())
}

pub fn sign(secret: &Key, message: &[u8]) -> [u8; 64] {
    SigningKey::from_bytes(secret).sign(message).to_bytes()
}

pub fn verify(public: &[u8], message: &[u8], signature: &[u8]) -> bool {
    let Ok(public) = <&Key>::try_from(public) else { return false };
    let Ok(signature) = <&[u8; 64]>::try_from(signature) else { return false };
    VerifyingKey::from_bytes(public)
        .is_ok_and(|key| key.verify_strict(message, &Signature::from_bytes(signature)).is_ok())
}

/// What a file key is bound to: the file it opens, so it cannot be moved.
fn file_info(link: &Id, writer: &Id, number: u64, file_id: &Id) -> Vec<u8> {
    [b"HoploDex file key v1".as_slice(), link, writer, &number.to_be_bytes(), file_id].concat()
}

/// `key` locked to `public`: the encapsulated key and the locked file key.
pub fn lock_key(
    public: &[u8],
    link: &Id,
    writer: &Id,
    number: u64,
    file_id: &Id,
    key: &Key,
) -> Option<(Key, [u8; 48])> {
    let public = <X25519HkdfSha256 as Kem>::PublicKey::from_bytes(public).ok()?;
    let (encapsulated, locked) =
        hpke::single_shot_seal::<ChaCha20Poly1305, HkdfSha256, X25519HkdfSha256>(
            &OpModeS::Base,
            &public,
            &file_info(link, writer, number, file_id),
            key,
            b"",
        )
        .ok()?;
    Some((encapsulated.to_bytes().into(), locked.try_into().ok()?))
}

pub fn unlock_key(
    secret: &[u8],
    link: &Id,
    writer: &Id,
    number: u64,
    file_id: &Id,
    encapsulated: &Key,
    locked: &[u8; 48],
) -> Option<Key> {
    let secret = <X25519HkdfSha256 as Kem>::PrivateKey::from_bytes(secret).ok()?;
    let encapsulated = <X25519HkdfSha256 as Kem>::EncappedKey::from_bytes(encapsulated).ok()?;
    hpke::single_shot_open::<ChaCha20Poly1305, HkdfSha256, X25519HkdfSha256>(
        &OpModeR::Base,
        &secret,
        &encapsulated,
        &file_info(link, writer, number, file_id),
        locked,
        b"",
    )
    .ok()?
    .try_into()
    .ok()
}

// -- The layout ---------------------------------------------------------------

/// Why a key was replaced.
pub const FIRST_OPENING: u8 = 1;
pub const MOVE: u8 = 2;

#[cfg(test)]
thread_local! {
    /// How many replacements this thread has verified, for tests.
    pub static VERIFIED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Replacement {
    pub reason: u8,
    pub time: u64,
    pub old_sign: Key,
    pub old_receive: Key,
    pub new_sign: Key,
    pub new_receive: Key,
    pub old_signature: [u8; 64],
    pub new_signature: [u8; 64],
}

impl Replacement {
    const BYTES: usize = 1 + 8 + 4 * 32 + 2 * 64;

    /// What both signatures cover.
    pub fn message(&self, link: &Id, writer: &Id) -> Vec<u8> {
        [
            b"HoploDex key replacement v1".as_slice(),
            link,
            writer,
            &[self.reason],
            &self.time.to_be_bytes(),
            &self.old_sign,
            &self.old_receive,
            &self.new_sign,
            &self.new_receive,
        ]
        .concat()
    }

    /// Signed by both the old signing key and the new one.
    pub fn verifies(&self, link: &Id, writer: &Id) -> bool {
        #[cfg(test)]
        VERIFIED.with(|n| n.set(n.get() + 1));
        let message = self.message(link, writer);
        verify(&self.old_sign, &message, &self.old_signature)
            && verify(&self.new_sign, &message, &self.new_signature)
    }
}

/// A file key locked to one copy.
#[derive(Debug, Clone)]
pub struct Recipient {
    pub copy: Id,
    pub key: Key,
    pub encapsulated: Key,
    pub locked: [u8; 48],
}

/// One waiting file a supplement opens for its recipient.
#[derive(Debug, Clone)]
pub struct Entry {
    pub writer: Id,
    pub number: u64,
    pub file_id: Id,
    pub encapsulated: Key,
    pub locked: [u8; 48],
}

#[derive(Debug, Clone)]
pub enum Body {
    Changes { database_len: u64, database_hash: [u8; 32], recipients: Vec<Recipient> },
    Supplement { recipient: Id, recipient_key: Key, entries: Vec<Entry> },
}

#[derive(Debug, Clone)]
pub struct Header {
    pub link: Id,
    pub writer: Id,
    pub file_id: Id,
    pub number: u64,
    pub previous_number: u64,
    pub previous_id: Id,
    pub reissues: u64,
    pub replacements: Vec<Replacement>,
    pub body: Body,
}

impl Header {
    /// The preamble and header: every byte the signature covers.
    pub fn encode(&self) -> Vec<u8> {
        let mut h = vec![u8::from(matches!(self.body, Body::Supplement { .. }))];
        h.extend(self.link);
        h.extend(self.writer);
        h.extend(self.file_id);
        h.extend(self.number.to_be_bytes());
        h.extend(self.previous_number.to_be_bytes());
        h.extend(self.previous_id);
        h.extend(self.reissues.to_be_bytes());
        h.extend((self.replacements.len() as u32).to_be_bytes());
        for r in &self.replacements {
            h.push(r.reason);
            h.extend(r.time.to_be_bytes());
            h.extend(r.old_sign);
            h.extend(r.old_receive);
            h.extend(r.new_sign);
            h.extend(r.new_receive);
            h.extend(r.old_signature);
            h.extend(r.new_signature);
        }
        match &self.body {
            Body::Changes { database_len, database_hash, recipients } => {
                h.extend(database_len.to_be_bytes());
                h.extend(database_hash);
                h.extend((recipients.len() as u32).to_be_bytes());
                for r in recipients {
                    h.extend(r.copy);
                    h.extend(r.key);
                    h.extend(r.encapsulated);
                    h.extend(r.locked);
                }
            }
            Body::Supplement { recipient, recipient_key, entries } => {
                h.extend(recipient);
                h.extend(recipient_key);
                h.extend((entries.len() as u32).to_be_bytes());
                for e in entries {
                    h.extend(e.writer);
                    h.extend(e.number.to_be_bytes());
                    h.extend(e.file_id);
                    h.extend(e.encapsulated);
                    h.extend(e.locked);
                }
            }
        }
        let mut bytes = MAGIC.to_vec();
        bytes.extend(VERSION.to_be_bytes());
        bytes.extend((h.len() as u32).to_be_bytes());
        bytes.append(&mut h);
        bytes
    }

    /// Reads a header, `bytes` being exactly the preamble and it. Its counts
    /// must fill it exactly; `None` when anything is off.
    pub fn parse(bytes: &[u8]) -> Option<Header> {
        let mut r = Reader { bytes, at: PREAMBLE };
        let kind = r.u8()?;
        let link = r.take()?;
        let writer = r.take()?;
        let file_id = r.take()?;
        let number = r.u64()?;
        let previous_number = r.u64()?;
        let previous_id = r.take()?;
        let reissues = r.u64()?;
        // The cap is checked on the count, before any record is parsed.
        if u32::from_be_bytes(r.bytes.get(r.at..r.at + 4)?.try_into().ok()?) as usize
            > REPLACEMENTS_MAX
        {
            return None;
        }
        let replacements = r.list(Replacement::BYTES, |r| {
            Some(Replacement {
                reason: r.u8().filter(|reason| matches!(*reason, FIRST_OPENING | MOVE))?,
                time: r.u64()?,
                old_sign: r.take()?,
                old_receive: r.take()?,
                new_sign: r.take()?,
                new_receive: r.take()?,
                old_signature: r.take()?,
                new_signature: r.take()?,
            })
        })?;
        let body = match kind {
            0 => Body::Changes {
                database_len: r.u64()?,
                database_hash: r.take()?,
                recipients: r.list(16 + 32 + 32 + 48, |r| {
                    Some(Recipient {
                        copy: r.take()?,
                        key: r.take()?,
                        encapsulated: r.take()?,
                        locked: r.take()?,
                    })
                })?,
            },
            1 => Body::Supplement {
                recipient: r.take()?,
                recipient_key: r.take()?,
                entries: r.list(16 + 8 + 16 + 32 + 48, |r| {
                    Some(Entry {
                        writer: r.take()?,
                        number: r.u64()?,
                        file_id: r.take()?,
                        encapsulated: r.take()?,
                        locked: r.take()?,
                    })
                })?,
            },
            _ => return None,
        };
        // Numbers are held in the database as signed 64-bit integers.
        let fits = [number, previous_number, reissues].iter().all(|n| i64::try_from(*n).is_ok());
        (r.at == bytes.len() && fits).then_some(Header {
            link,
            writer,
            file_id,
            number,
            previous_number,
            previous_id,
            reissues,
            replacements,
            body,
        })
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let out = self.bytes.get(self.at..self.at.checked_add(N)?)?.try_into().ok()?;
        self.at += N;
        Some(out)
    }

    fn u8(&mut self) -> Option<u8> {
        self.take().map(u8::from_be_bytes)
    }

    fn u64(&mut self) -> Option<u64> {
        self.take().map(u64::from_be_bytes)
    }

    /// A counted list; the count is checked against what is left before
    /// anything is allocated for it.
    fn list<T>(&mut self, size: usize, item: impl Fn(&mut Self) -> Option<T>) -> Option<Vec<T>> {
        let count = u32::from_be_bytes(self.take()?) as usize;
        if count.checked_mul(size)? > self.bytes.len() - self.at {
            return None;
        }
        (0..count).map(|_| item(self)).collect()
    }
}
