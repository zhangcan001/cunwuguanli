use crate::security::{self, Secret};
use aes_gcm::{
    aead::{
        stream::{DecryptorBE32, EncryptorBE32},
        Payload,
    },
    Aes256Gcm,
};
use argon2::{Algorithm, Argon2, Params, Version};
use hkdf::Hkdf;
use sha2::Sha256;
use std::io::{self, Read, Write};
use zeroize::Zeroizing;

const MAGIC: &[u8; 6] = b"VMBAK\x01";
const HEADER_SIZE: usize = 30;
const CHUNK: usize = 1024 * 1024;
const SALT_START: usize = 7;
const NONCE_START: usize = 23;
const TAG: usize = 16;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Protection {
    Device,
    Password,
}
impl Protection {
    pub(super) fn code(self) -> &'static str {
        match self {
            Self::Device => "device",
            Self::Password => "portable_password",
        }
    }
}

fn invalid() -> io::Error {
    io::Error::other("invalid backup envelope")
}

fn key(header: &[u8; HEADER_SIZE], device: Option<&Secret>, password: &str) -> io::Result<Secret> {
    let salt = &header[SALT_START..NONCE_START];
    let mut key = Zeroizing::new([0; 32]);
    match header[6] {
        0 => Hkdf::<Sha256>::new(Some(salt), device.ok_or_else(invalid)?.as_ref())
            .expand(b"village-management/backup/v1", key.as_mut())
            .map_err(|_| invalid())?,
        1 if !password.is_empty() && password.len() <= 1024 => {
            let params = Params::new(65536, 3, 1, Some(32)).map_err(|_| invalid())?;
            Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
                .hash_password_into(password.as_bytes(), salt, key.as_mut())
                .map_err(|_| invalid())?;
        }
        _ => return Err(invalid()),
    }
    Ok(key)
}

pub(super) fn protection<R: Read>(mut source: R) -> io::Result<Protection> {
    let mut header = [0; HEADER_SIZE];
    source.read_exact(&mut header)?;
    read_kind(&header)
}

fn read_kind(header: &[u8; HEADER_SIZE]) -> io::Result<Protection> {
    if !header.starts_with(MAGIC) {
        return Err(invalid());
    }
    match header[6] {
        0 => Ok(Protection::Device),
        1 => Ok(Protection::Password),
        _ => Err(invalid()),
    }
}

pub(super) struct Encoder<W> {
    output: W,
    header: [u8; HEADER_SIZE],
    stream: EncryptorBE32<Aes256Gcm>,
}

impl<W: Write> Encoder<W> {
    pub(super) fn new(
        mut output: W,
        protection: Protection,
        device: Option<&Secret>,
        password: &str,
    ) -> io::Result<Self> {
        let mut header = [0; HEADER_SIZE];
        header[..6].copy_from_slice(MAGIC);
        header[6] = u8::from(protection == Protection::Password);
        getrandom::fill(&mut header[SALT_START..]).map_err(|_| invalid())?;
        let key = key(&header, device, password)?;
        let stream = EncryptorBE32::new(key.as_ref().into(), (&header[NONCE_START..]).into());
        output.write_all(&header)?;
        Ok(Self {
            output,
            header,
            stream,
        })
    }

    pub(super) fn frame(&mut self, data: &[u8]) -> io::Result<()> {
        self.output.write_all(
            &self
                .stream
                .encrypt_next(Payload {
                    msg: data,
                    aad: &self.header,
                })
                .map_err(|_| invalid())?,
        )
    }

    pub(super) fn file(&mut self, mut source: impl Read, mut bytes: u64) -> io::Result<()> {
        let mut buffer = Zeroizing::new(vec![0; CHUNK]);
        while bytes > 0 {
            let count = bytes.min(CHUNK as u64) as usize;
            source.read_exact(&mut buffer[..count])?;
            self.frame(&buffer[..count])?;
            bytes -= count as u64;
        }
        if source.read(&mut [0])? != 0 {
            return Err(invalid());
        }
        Ok(())
    }

    pub(super) fn finish(mut self) -> io::Result<W> {
        self.output.write_all(
            &self
                .stream
                .encrypt_last(Payload {
                    msg: &[],
                    aad: &self.header,
                })
                .map_err(|_| invalid())?,
        )?;
        self.output.flush()?;
        Ok(self.output)
    }
}

pub(super) struct Decoder<R> {
    source: R,
    header: [u8; HEADER_SIZE],
    stream: DecryptorBE32<Aes256Gcm>,
}

impl<R: Read> Decoder<R> {
    pub(super) fn new(mut source: R, device: Option<&Secret>, password: &str) -> io::Result<Self> {
        let mut header = [0; HEADER_SIZE];
        source.read_exact(&mut header)?;
        read_kind(&header)?;
        let key = key(&header, device, password)?;
        let stream = DecryptorBE32::new(key.as_ref().into(), (&header[NONCE_START..]).into());
        Ok(Self {
            source,
            header,
            stream,
        })
    }

    pub(super) fn frame(&mut self, count: usize) -> io::Result<Zeroizing<Vec<u8>>> {
        let mut encrypted = vec![0; count + TAG];
        self.source.read_exact(&mut encrypted)?;
        self.stream
            .decrypt_next(Payload {
                msg: &encrypted,
                aad: &self.header,
            })
            .map(Zeroizing::new)
            .map_err(|_| invalid())
    }

    pub(super) fn file(&mut self, mut target: impl Write, mut bytes: u64) -> io::Result<()> {
        while bytes > 0 {
            let count = bytes.min(CHUNK as u64) as usize;
            target.write_all(&self.frame(count)?)?;
            bytes -= count as u64;
        }
        Ok(())
    }

    pub(super) fn finish(mut self) -> io::Result<()> {
        let mut end = [0; TAG];
        self.source.read_exact(&mut end)?;
        self.stream
            .decrypt_last(Payload {
                msg: &end,
                aad: &self.header,
            })
            .map_err(|_| invalid())?;
        if self.source.read(&mut [0])? != 0 {
            return Err(invalid());
        }
        Ok(())
    }
}

pub(super) fn password_valid(password: &str) -> bool {
    password.chars().count() >= 12
        && password.len() <= 1024
        && !password.chars().all(char::is_whitespace)
}

pub(super) fn secret(bytes: &[u8]) -> io::Result<Secret> {
    let mut result = Zeroizing::new([0; 32]);
    if bytes.len() != result.len() {
        return Err(invalid());
    }
    result.copy_from_slice(bytes);
    Ok(result)
}

pub(super) fn device_key(root: &std::path::Path, create: bool) -> io::Result<Secret> {
    let path = root.join("config/backup.dpapi");
    match crate::storage::open_key(&path) {
        Ok(key) => Ok(key),
        Err(error) if error.kind() == io::ErrorKind::NotFound && create => {
            for directory in ["backups", "backups/pre-upgrade"] {
                let entries = match std::fs::read_dir(root.join(directory)) {
                    Ok(entries) => entries,
                    Err(error)
                        if error.kind() == io::ErrorKind::NotFound
                            && directory == "backups/pre-upgrade" =>
                    {
                        continue
                    }
                    Err(error) => return Err(error),
                };
                for entry in entries {
                    let path = entry?.path();
                    if path.extension().is_some_and(|ext| ext == "vmbackup")
                        && (directory == "backups/pre-upgrade"
                            || super::files::regular(&path)
                                .and_then(protection)
                                .is_ok_and(|kind| kind == Protection::Device))
                    {
                        return Err(io::Error::other("device backup key is missing"));
                    }
                }
            }
            let key = security::random_secret()?;
            let mut staging = tempfile::NamedTempFile::new_in(root.join("config"))?;
            staging.write_all(&security::protect(&key)?)?;
            staging.as_file().sync_all()?;
            super::files::publish_durable(staging, &path, false).map_err(io::Error::other)?;
            Ok(key)
        }
        Err(error) => Err(error),
    }
}
