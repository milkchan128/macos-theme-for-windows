//! 업데이트 파일 서명. Windows 내장 CNG의 ECDSA P-256 + SHA-256을 쓴다.
use windows::Win32::Security::Cryptography::*;
use windows::core::{Error, Result};

const PUBLIC_MAGIC: u32 = 0x3153_4345; // ECS1
const PRIVATE_MAGIC: u32 = 0x3253_4345; // ECS2

pub fn sha256(data: &[u8]) -> Result<[u8; 32]> {
    let mut out = [0u8; 32];
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, data, &mut out).ok()? };
    Ok(out)
}

struct Key(BCRYPT_KEY_HANDLE);
impl Drop for Key {
    fn drop(&mut self) {
        let _ = unsafe { BCryptDestroyKey(self.0) };
    }
}
fn import(private: bool, raw: &[u8]) -> Result<Key> {
    if raw.len() != if private { 96 } else { 64 } {
        return Err(Error::empty());
    }
    let mut blob = if private { PRIVATE_MAGIC } else { PUBLIC_MAGIC }.to_le_bytes().to_vec();
    blob.extend(32u32.to_le_bytes());
    blob.extend(raw);
    let mut k = Default::default();
    unsafe {
        BCryptImportKeyPair(BCRYPT_ECDSA_P256_ALG_HANDLE, None, if private { BCRYPT_ECCPRIVATE_BLOB } else { BCRYPT_ECCPUBLIC_BLOB }, &mut k, &blob, 0).ok()?;
    }
    Ok(Key(k))
}

/// (개인 키 96바이트, 공개 키 64바이트)
pub fn generate() -> Result<(Vec<u8>, Vec<u8>)> {
    unsafe {
        let mut h = Default::default();
        BCryptGenerateKeyPair(BCRYPT_ECDSA_P256_ALG_HANDLE, &mut h, 256, 0).ok()?;
        let k = Key(h);
        BCryptFinalizeKeyPair(k.0, 0).ok()?;
        let mut b = [0u8; 104];
        let mut n = 0;
        BCryptExportKey(k.0, None, BCRYPT_ECCPRIVATE_BLOB, Some(&mut b), &mut n, 0).ok()?;
        Ok((b[8..104].to_vec(), b[8..72].to_vec()))
    }
}
pub fn sign(private: &[u8], data: &[u8]) -> Result<Vec<u8>> {
    let k = import(true, private)?;
    let hash = sha256(data)?;
    let mut out = vec![0u8; 64];
    let mut n = 0;
    unsafe { BCryptSignHash(k.0, None, &hash, Some(&mut out), &mut n, BCRYPT_FLAGS(0)).ok()? };
    out.truncate(n as usize);
    Ok(out)
}
pub fn verify(public: &[u8], data: &[u8], signature: &[u8]) -> bool {
    let check = || -> Result<()> {
        let k = import(false, public)?;
        let hash = sha256(data)?;
        unsafe { BCryptVerifySignature(k.0, None, &hash, signature, BCRYPT_FLAGS(0)).ok() }
    };
    signature.len() == 64 && check().is_ok()
}

pub fn to_hex(b: &[u8]) -> String {
    b.iter().map(|v| format!("{v:02x}")).collect()
}
pub fn from_hex(s: &str) -> Option<Vec<u8>> {
    let s = s.trim();
    (s.len().is_multiple_of(2) && s.is_ascii()).then(|| (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect())?
}

/// 앱에 박아 두는 공개 키.
pub fn update_key() -> Vec<u8> {
    from_hex(include_str!("../../../assets/update-key.pub")).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn 서명한_내용만_통과한다() {
        let (private, public) = generate().unwrap();
        let sig = sign(&private, b"setup").unwrap();
        assert!(verify(&public, b"setup", &sig));
        assert!(!verify(&public, b"setuq", &sig));
        assert!(!verify(&public, b"setup", &sig[..63]));
        assert!(!verify(&generate().unwrap().1, b"setup", &sig));
        assert!(!verify(&[], b"setup", &sig));
    }
    #[test]
    fn 내장_공개_키가_올바르다() {
        assert_eq!(update_key().len(), 64);
        assert!(import(false, &update_key()).is_ok());
    }
}
