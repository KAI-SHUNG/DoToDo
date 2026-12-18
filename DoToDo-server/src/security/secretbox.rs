use argon2::password_hash::rand_core::{OsRng, RngCore};
use base64::{Engine, engine::general_purpose::STANDARD};
use chacha20poly1305::{
    KeyInit, XChaCha20Poly1305, XNonce,
    aead::{Aead, Payload},
};
use std::fs;
use std::path::Path;

const ENC_PREFIX: &str = "enc:v1:";

#[derive(Clone)]
pub struct SecretBox {
    key: [u8; 32],
}

impl SecretBox {
    pub fn from_bytes(key: [u8; 32]) -> Self {
        Self { key }
    }

    pub fn generate() -> Self {
        let mut key = [0u8; 32];
        OsRng.fill_bytes(&mut key);
        Self { key }
    }

    pub fn load_or_create(path: &Path) -> Result<Self, std::io::Error> {
        if let Ok(env_key) = std::env::var("DOTODO_SECRET_KEY")
            && !env_key.trim().is_empty()
        {
            let bytes = STANDARD
                .decode(env_key.trim())
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
            if bytes.len() == 32 {
                let mut key = [0u8; 32];
                key.copy_from_slice(&bytes);
                return Ok(Self { key });
            }
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "DOTODO_SECRET_KEY must decode to exactly 32 bytes",
            ));
        }

        if path.exists() {
            let bytes = fs::read(path)?;
            if bytes.len() == 32 {
                let mut key = [0u8; 32];
                key.copy_from_slice(&bytes);
                return Ok(Self { key });
            }
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!(
                    "existing secret key at {} has invalid length {} (expected 32 bytes)",
                    path.display(),
                    bytes.len()
                ),
            ));
        }

        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let sb = Self::generate();
        fs::write(path, sb.key)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
        }
        Ok(sb)
    }

    pub fn encrypt(&self, plaintext: &str, aad: &[u8]) -> Result<String, String> {
        let cipher = XChaCha20Poly1305::new((&self.key).into());
        let mut nonce_bytes = [0u8; 24];
        OsRng.fill_bytes(&mut nonce_bytes);
        let nonce = XNonce::from_slice(&nonce_bytes);
        let ciphertext = cipher
            .encrypt(
                nonce,
                Payload {
                    msg: plaintext.as_bytes(),
                    aad,
                },
            )
            .map_err(|e| e.to_string())?;
        let mut combined = Vec::with_capacity(24 + ciphertext.len());
        combined.extend_from_slice(&nonce_bytes);
        combined.extend_from_slice(&ciphertext);
        Ok(format!("{ENC_PREFIX}{}", STANDARD.encode(combined)))
    }

    pub fn decrypt(&self, encoded: &str, aad: &[u8]) -> Result<String, String> {
        let Some(b64) = encoded.strip_prefix(ENC_PREFIX) else {
            return Ok(encoded.to_string());
        };
        let combined = STANDARD.decode(b64).map_err(|e| e.to_string())?;
        if combined.len() <= 24 {
            return Err("invalid ciphertext".into());
        }
        let (nonce_bytes, ct) = combined.split_at(24);
        let cipher = XChaCha20Poly1305::new((&self.key).into());
        let pt = cipher
            .decrypt(
                XNonce::from_slice(nonce_bytes),
                Payload { msg: ct, aad },
            )
            .map_err(|e| e.to_string())?;
        String::from_utf8(pt).map_err(|e| e.to_string())
    }
}

pub fn redact_secret(secret: &str) -> String {
    let chars: Vec<char> = secret.chars().collect();
    if chars.len() <= 8 {
        return "****".to_string();
    }
    let head: String = chars[..4].iter().collect();
    let tail: String = chars[chars.len() - 4..].iter().collect();
    format!("{head}…{tail}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_encrypt_decrypt() {
        let sb = SecretBox::generate();
        let enc = sb.encrypt("my-bark-key-123456", b"channel-1").unwrap();
        assert!(enc.starts_with("enc:v1:"));
        let dec = sb.decrypt(&enc, b"channel-1").unwrap();
        assert_eq!(dec, "my-bark-key-123456");
        assert!(sb.decrypt(&enc, b"wrong-channel").is_err());
    }

    #[test]
    fn redacts_secret_cleanly() {
        assert_eq!(redact_secret("abcdefgh12345678"), "abcd…5678");
        assert_eq!(redact_secret("short"), "****");
    }
}
