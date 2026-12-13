use argon2::password_hash::rand_core::{OsRng, RngCore};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use sha2::{Digest, Sha256};

pub const TOKEN_PREFIX_SESSION: &str = "dtd_s_";
pub const TOKEN_PREFIX_API: &str = "dtd_a_";
pub const TOKEN_PREFIX_TICKET: &str = "dtd_t_";

pub fn generate_token(prefix: &str, random_bytes: usize) -> String {
    let mut buf = vec![0u8; random_bytes];
    OsRng.fill_bytes(&mut buf);
    format!("{prefix}{}", URL_SAFE_NO_PAD.encode(buf))
}

pub fn hash_token(token: &str) -> Vec<u8> {
    let mut hasher = Sha256::new();
    hasher.update(token.as_bytes());
    hasher.finalize().to_vec()
}
