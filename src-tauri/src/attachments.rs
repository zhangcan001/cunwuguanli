use crate::security::{self, Secret};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{self, Read, Write},
    path::PathBuf,
};
use uuid::Uuid;
use zeroize::Zeroizing;

const MAGIC: &[u8] = b"VMATT\x01";
pub(crate) const MAX_CLEAR_SIZE: usize = 32 * 1024 * 1024;
const MAX_ENVELOPE_SIZE: usize =
    MAX_CLEAR_SIZE + MAGIC.len() + security::NONCE_LEN + security::TAG_LEN;

pub struct AttachmentStore {
    root: PathBuf,
    key: Secret,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AttachmentMetadata {
    pub id: Uuid,
    pub byte_size: usize,
    pub encrypted_byte_size: usize,
    pub sha256: [u8; 32],
    pub encrypted_sha256: [u8; 32],
}

impl AttachmentStore {
    pub fn new(root: PathBuf, key: Secret) -> Self {
        Self { root, key }
    }

    pub fn save(&self, clear: &[u8]) -> io::Result<AttachmentMetadata> {
        if clear.len() > MAX_CLEAR_SIZE {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "attachment exceeds P0 limit",
            ));
        }
        let id = Uuid::new_v4();
        let mut envelope = MAGIC.to_vec();
        envelope.extend(security::seal(&self.key, clear, &Self::aad(id))?);
        let info = AttachmentMetadata {
            id,
            byte_size: clear.len(),
            encrypted_byte_size: envelope.len(),
            sha256: Sha256::digest(clear).into(),
            encrypted_sha256: Sha256::digest(&envelope).into(),
        };
        let mut staged = tempfile::NamedTempFile::new_in(&self.root)?;
        staged.write_all(&envelope)?;
        staged.as_file().sync_all()?;
        staged.persist_noclobber(self.path(id))?;
        Ok(info)
    }

    pub fn load(&self, info: &AttachmentMetadata) -> io::Result<Zeroizing<Vec<u8>>> {
        let mut envelope = Vec::new();
        File::open(self.path(info.id))?
            .take(MAX_ENVELOPE_SIZE as u64 + 1)
            .read_to_end(&mut envelope)?;
        if envelope.len() > MAX_ENVELOPE_SIZE
            || envelope.len() != info.encrypted_byte_size
            || <[u8; 32]>::from(Sha256::digest(&envelope)) != info.encrypted_sha256
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "encrypted attachment integrity failure",
            ));
        }
        let payload = envelope.strip_prefix(MAGIC).ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidData, "unsupported attachment format")
        })?;
        let clear = security::unseal(&self.key, payload, &Self::aad(info.id))?;
        if clear.len() != info.byte_size || <[u8; 32]>::from(Sha256::digest(&*clear)) != info.sha256
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "clear attachment integrity failure",
            ));
        }
        Ok(clear)
    }

    pub(crate) fn discard_unlinked(&self, id: Uuid) {
        let _ = std::fs::remove_file(self.path(id));
    }

    pub(crate) fn path(&self, id: Uuid) -> PathBuf {
        self.root.join(format!("{id}.vma"))
    }

    fn aad(id: Uuid) -> Vec<u8> {
        [MAGIC, id.as_bytes()].concat()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    #[ignore = "run separately for the P11 synthetic performance receipt"]
    fn p11_measure_legacy_attachment() {
        let dir = tempfile::tempdir().unwrap();
        let store = AttachmentStore::new(dir.path().to_path_buf(), security::random_secret().unwrap());
        let synthetic = vec![0xA5; MAX_CLEAR_SIZE];
        let start = std::time::Instant::now();
        let metadata = store.save(&synthetic).unwrap();
        let save = start.elapsed();
        let start = std::time::Instant::now();
        let clear = store.load(&metadata).unwrap();
        let load = start.elapsed();
        assert_eq!(&clear[..], &synthetic[..]);
        println!("P11 VMATT1 {} MiB encrypted_write_ms={:.2} authenticated_read_ms={:.2}", MAX_CLEAR_SIZE/(1024*1024), save.as_secs_f64()*1000.0, load.as_secs_f64()*1000.0);
    }

    #[test]
    fn aes256_gcm_encrypts_and_authenticates_attachments() {
        let key = security::random_secret().unwrap();
        let clear = b"P0 synthetic confidential attachment";
        let a = security::seal(&key, clear, b"fixture").unwrap();
        let b = security::seal(&key, clear, b"fixture").unwrap();
        assert_ne!(&a[..security::NONCE_LEN], &b[..security::NONCE_LEN]);
        assert!(security::unseal(&key, &a, b"wrong AAD").is_err());

        let dir = tempfile::tempdir().unwrap();
        let store = AttachmentStore::new(dir.path().to_path_buf(), key);
        let info = store.save(clear).unwrap();
        assert_eq!(&store.load(&info).unwrap()[..], clear);
        let path = store.path(info.id);
        let mut tampered = fs::read(&path).unwrap();
        assert!(!tampered.windows(clear.len()).any(|part| part == clear));
        let content_index = MAGIC.len() + security::NONCE_LEN;
        tampered[content_index] ^= 1;
        fs::write(&path, &tampered).unwrap();
        assert!(store.load(&info).is_err());
        let mut recomputed = info;
        recomputed.encrypted_sha256 = Sha256::digest(&tampered).into();
        assert_eq!(
            store.load(&recomputed).unwrap_err().to_string(),
            "authentication failed"
        );
        println!(
            "AES-256-GCM round trip; nonce uniqueness sample; wrong AAD and tampering rejected"
        );
    }
}
