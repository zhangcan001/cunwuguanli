use aes_gcm::{
    aead::{Aead, Payload},
    Aes256Gcm, KeyInit, Nonce,
};
use hkdf::Hkdf;
use sha2::Sha256;
use std::{io, ptr, slice};
use windows_sys::Win32::{
    Foundation::LocalFree,
    Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    },
};
use zeroize::{Zeroize, Zeroizing};

pub type Secret = Zeroizing<[u8; 32]>;

pub fn random_secret() -> io::Result<Secret> {
    let mut secret = Zeroizing::new([0; 32]);
    getrandom::fill(secret.as_mut())
        .map_err(|_| io::Error::other("Windows random source unavailable"))?;
    Ok(secret)
}

pub fn protect(secret: &Secret) -> io::Result<Vec<u8>> {
    let source = blob(secret.as_ref())?;
    let mut output = empty_blob();
    // Windows allocates the result with LocalAlloc. Current-user scope is the default.
    let ok = unsafe {
        CryptProtectData(
            &source,
            ptr::null(),
            ptr::null(),
            ptr::null(),
            ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    let bytes = unsafe { slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec() };
    unsafe { LocalFree(output.pbData.cast()) };
    Ok(bytes)
}

pub fn unprotect(bytes: &[u8]) -> io::Result<Secret> {
    let source = blob(bytes)?;
    let mut output = empty_blob();
    let ok = unsafe {
        CryptUnprotectData(
            &source,
            ptr::null_mut(),
            ptr::null(),
            ptr::null(),
            ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    let clear = unsafe { slice::from_raw_parts_mut(output.pbData, output.cbData as usize) };
    let mut secret = Zeroizing::new([0_u8; 32]);
    let valid = clear.len() == secret.len();
    if valid {
        secret.copy_from_slice(clear);
    }
    clear.zeroize();
    unsafe { LocalFree(output.pbData.cast()) };
    if !valid {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid master key length",
        ));
    }
    Ok(secret)
}

fn blob(bytes: &[u8]) -> io::Result<CRYPT_INTEGER_BLOB> {
    Ok(CRYPT_INTEGER_BLOB {
        cbData: bytes
            .len()
            .try_into()
            .map_err(|_| io::ErrorKind::InvalidInput)?,
        pbData: bytes.as_ptr().cast_mut(),
    })
}

fn empty_blob() -> CRYPT_INTEGER_BLOB {
    CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: ptr::null_mut(),
    }
}

pub fn derive(master: &Secret, purpose: &[u8]) -> Secret {
    let mut key = Zeroizing::new([0; 32]);
    Hkdf::<Sha256>::new(Some(b"village-management/v1"), master.as_ref())
        .expand(purpose, key.as_mut())
        .expect("32 bytes is within the HKDF-SHA-256 output limit");
    key
}

pub const NONCE_LEN: usize = 12;
pub const TAG_LEN: usize = 16;

pub fn seal(key: &Secret, clear: &[u8], aad: &[u8]) -> io::Result<Vec<u8>> {
    let mut nonce = [0; NONCE_LEN];
    getrandom::fill(&mut nonce).map_err(|_| io::Error::other("nonce generation failed"))?;
    let cipher = Aes256Gcm::new(key.as_ref().into());
    let encrypted = cipher
        .encrypt(Nonce::from_slice(&nonce), Payload { msg: clear, aad })
        .map_err(|_| io::Error::other("encryption failed"))?;
    let mut envelope = Vec::with_capacity(nonce.len() + encrypted.len());
    envelope.extend_from_slice(&nonce);
    envelope.extend_from_slice(&encrypted);
    Ok(envelope)
}

pub fn unseal(key: &Secret, envelope: &[u8], aad: &[u8]) -> io::Result<Zeroizing<Vec<u8>>> {
    if envelope.len() < NONCE_LEN + TAG_LEN {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid envelope",
        ));
    }
    let (nonce, encrypted) = envelope.split_at(NONCE_LEN);
    let cipher = Aes256Gcm::new(key.as_ref().into());
    cipher
        .decrypt(
            Nonce::from_slice(nonce),
            Payload {
                msg: encrypted,
                aad,
            },
        )
        .map(Zeroizing::new)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "authentication failed"))
}
