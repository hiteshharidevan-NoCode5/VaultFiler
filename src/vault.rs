use argon2::Argon2;
use chacha20poly1305::{
    aead::{Aead, KeyInit},
    XChaCha20Poly1305, XNonce,
};
use rand::RngCore;
use std::fs;
use std::path::Path;
use zeroize::Zeroize;

pub fn derive_key(pin: &str, salt: &[u8; 16]) -> Result<[u8; 32], String> {
    let mut key = [0u8; 32];
    Argon2::default()
        .hash_password_into(pin.as_bytes(), salt, &mut key)
        .map_err(|e| e.to_string())?;
    Ok(key)
}

pub fn encrypt_file(src: &Path, dst: &Path, pin: &str) -> Result<(), String> {
    let plaintext = fs::read(src).map_err(|e| e.to_string())?;
    let mut salt = [0u8; 16];
    let mut nonce_bytes = [0u8; 24];
    rand::thread_rng().fill_bytes(&mut salt);
    rand::thread_rng().fill_bytes(&mut nonce_bytes);

    let mut key = derive_key(pin, &salt)?;
    let cipher = XChaCha20Poly1305::new((&key).into());
    let ciphertext = cipher
        .encrypt(XNonce::from_slice(&nonce_bytes), plaintext.as_ref())
        .map_err(|_| "Encryption failed".to_string())?;
    key.zeroize();

    let mut output = Vec::with_capacity(40 + ciphertext.len());
    output.extend_from_slice(&salt);
    output.extend_from_slice(&nonce_bytes);
    output.extend_from_slice(&ciphertext);

    fs::write(dst, output).map_err(|e| e.to_string())
}

pub fn decrypt_file_to_memory(src: &Path, pin: &str) -> Result<Vec<u8>, String> {
    let data = fs::read(src).map_err(|e| e.to_string())?;
    if data.len() < 40 {
        return Err("Corrupted vault file".into());
    }
    let mut salt = [0u8; 16];
    salt.copy_from_slice(&data[..16]);
    let nonce = XNonce::from_slice(&data[16..40]);

    let mut key = derive_key(pin, &salt)?;
    let cipher = XChaCha20Poly1305::new((&key).into());
    let plaintext = cipher
        .decrypt(nonce, &data[40..])
        .map_err(|_| "Wrong PIN or corrupted file".to_string());
    key.zeroize();
    plaintext
}
