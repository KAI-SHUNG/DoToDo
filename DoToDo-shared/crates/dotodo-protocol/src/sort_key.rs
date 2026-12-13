use serde::{Deserialize, Serialize};
use std::fmt;

/// Base62 lexicographically ordered fractional index key.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(value_type = String, example = "a0V"))]
pub struct SortKey(pub String);

impl SortKey {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Default for SortKey {
    fn default() -> Self {
        key_between(None, None)
    }
}

impl fmt::Display for SortKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl From<String> for SortKey {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<&str> for SortKey {
    fn from(value: &str) -> Self {
        Self(value.to_string())
    }
}

const ALPHABET: &[u8; 62] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
const MIN_IDX: usize = 0;
const MAX_IDX: usize = 61;
const MID_CHAR: char = 'V'; // index 31

fn char_index(b: u8) -> usize {
    match b {
        b'0'..=b'9' => (b - b'0') as usize,
        b'A'..=b'Z' => (b - b'A') as usize + 10,
        b'a'..=b'z' => (b - b'a') as usize + 36,
        _ => MIN_IDX,
    }
}

/// Generate a lexicographically ordered base62 key strictly between `a` and `b`.
///
/// Precondition: if both `a` and `b` are `Some`, `a < b`.
pub fn key_between(a: Option<&str>, b: Option<&str>) -> SortKey {
    let a = a.unwrap_or("");
    let b = b.unwrap_or("");

    if a.is_empty() && b.is_empty() {
        return SortKey(MID_CHAR.to_string());
    }

    let a_bytes = a.as_bytes();
    let b_bytes = b.as_bytes();
    let mut out = String::new();
    let mut i = 0usize;

    loop {
        let lo = if i < a_bytes.len() {
            char_index(a_bytes[i])
        } else {
            MIN_IDX
        };
        let hi = if b.is_empty() {
            MAX_IDX + 1
        } else if i < b_bytes.len() {
            char_index(b_bytes[i])
        } else {
            // Reached end of b while prefix matched; lo must be < hi in valid inputs.
            MAX_IDX + 1
        };

        if hi > lo + 1 {
            let mid = (lo + hi) / 2;
            out.push(ALPHABET[mid] as char);
            return SortKey(out);
        }

        // Adjacent or equal at position i: emit `lo` and continue deeper.
        out.push(ALPHABET[lo] as char);
        i += 1;

        // If `b` was non-empty and we have diverged (`lo < hi`), from now on
        // any suffix after `lo` is strictly less than `b`, so drop the upper bound.
        if !b.is_empty() && i <= b_bytes.len() && lo < hi {
            // Now we just need something > a[i..]
            let rest_a = if i < a_bytes.len() { &a[i..] } else { "" };
            let tail = key_after(rest_a);
            out.push_str(&tail);
            return SortKey(out);
        }
    }
}

fn key_after(a: &str) -> String {
    let a_bytes = a.as_bytes();
    let mut out = String::new();
    for &byte in a_bytes {
        let lo = char_index(byte);
        if lo < MAX_IDX {
            let mid = (lo + MAX_IDX + 1) / 2;
            out.push(ALPHABET[mid] as char);
            return out;
        }
        out.push(ALPHABET[MAX_IDX] as char);
    }
    out.push(MID_CHAR);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_ordered_keys() {
        let k1 = key_between(None, None);
        let k2 = key_between(Some(k1.as_str()), None);
        let k0 = key_between(None, Some(k1.as_str()));
        assert!(k0 < k1);
        assert!(k1 < k2);

        let k_mid = key_between(Some(k1.as_str()), Some(k2.as_str()));
        assert!(k1 < k_mid && k_mid < k2);
    }

    #[test]
    fn repeated_midpoint_insertions_stay_strictly_ordered() {
        let left = SortKey::from("A");
        let mut right = SortKey::from("B");
        for _ in 0..40 {
            let mid = key_between(Some(left.as_str()), Some(right.as_str()));
            assert!(left < mid, "{left} < {mid}");
            assert!(mid < right, "{mid} < {right}");
            right = mid;
        }
    }

    #[test]
    fn repeated_append_stays_strictly_ordered() {
        let mut prev = key_between(None, None);
        for _ in 0..50 {
            let next = key_between(Some(prev.as_str()), None);
            assert!(prev < next, "{prev} < {next}");
            prev = next;
        }
    }

    #[test]
    fn repeated_prepend_stays_strictly_ordered() {
        let mut next = key_between(None, None);
        for _ in 0..50 {
            let prev = key_between(None, Some(next.as_str()));
            assert!(prev < next, "{prev} < {next}");
            next = prev;
        }
    }
}
