use aes_gcm::{
    Aes256Gcm, Nonce,
    aead::{Aead, KeyInit},
};
use anyhow::{Result, anyhow, ensure};
use base64::{
    Engine,
    engine::general_purpose::{STANDARD_NO_PAD, URL_SAFE_NO_PAD},
};
use rand::{RngCore, rngs::OsRng};
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

pub fn token() -> String {
    let mut b = [0; 32];
    OsRng.fill_bytes(&mut b);
    URL_SAFE_NO_PAD.encode(b)
}
pub fn id() -> String {
    token()[..22].to_owned()
}
pub fn totp_secret() -> String {
    let mut b = [0; 20];
    OsRng.fill_bytes(&mut b);
    data_encoding::BASE32_NOPAD.encode(&b)
}
pub fn digest(value: &str) -> String {
    hex::encode(Sha256::digest(value.as_bytes()))
}
pub fn challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}
pub fn password_hash(value: &str) -> Result<String> {
    ensure!((10..=72).contains(&value.len()), "密码需要 10–72 个字节");
    Ok(bcrypt::hash(value, 10)?)
}
pub fn password_matches(value: &str, hash: &str) -> bool {
    value.len() <= 72 && bcrypt::verify(value, hash).unwrap_or(false)
}
pub fn open(key: &[u8; 32], encoded: &str) -> Result<Zeroizing<Vec<u8>>> {
    if encoded.is_empty() {
        return Ok(Zeroizing::new(vec![]));
    }
    let bytes = STANDARD_NO_PAD
        .decode(encoded)
        .map_err(|_| anyhow!("加密字段格式错误"))?;
    ensure!(bytes.len() >= 28, "加密字段长度错误");
    Ok(Zeroizing::new(
        Aes256Gcm::new(key.into())
            .decrypt(Nonce::from_slice(&bytes[..12]), &bytes[12..])
            .map_err(|_| anyhow!("主密钥与加密字段不匹配"))?,
    ))
}
pub fn seal(key: &[u8; 32], plaintext: &[u8]) -> Result<String> {
    if plaintext.is_empty() {
        return Ok(String::new());
    }
    let mut nonce = [0; 12];
    OsRng.try_fill_bytes(&mut nonce)?;
    let encrypted = Aes256Gcm::new(key.into())
        .encrypt((&nonce).into(), plaintext)
        .map_err(|_| anyhow!("加密失败"))?;
    Ok(STANDARD_NO_PAD.encode([nonce.as_slice(), &encrypted].concat()))
}
