use crate::error::AppError;
use crate::store::SqliteStore;
use crate::store::traits::IdempotencyRepo;
use async_trait::async_trait;
use dotodo_protocol::{SessionId, Timestamp};
use sha2::{Digest, Sha256};

pub enum IdempotencyHit {
    Replay { status: u16, body: String },
    Conflict,
    Miss,
}

pub fn hash_request_body(body: &[u8]) -> Vec<u8> {
    let mut h = Sha256::new();
    h.update(body);
    h.finalize().to_vec()
}

#[async_trait]
impl IdempotencyRepo for SqliteStore {
    async fn check_idempotency(
        &self,
        session_id: SessionId,
        key: &str,
        req_hash: &[u8],
        now: Timestamp,
    ) -> Result<IdempotencyHit, AppError> {
        let cutoff = now.as_millisecond() - 86_400_000;
        let row: Option<(Vec<u8>, i64, String, i64)> = sqlx::query_as(
            "SELECT request_hash, response_status, response_body, created_at \
             FROM idempotency_keys WHERE session_id = ? AND key = ?",
        )
        .bind(session_id.to_string())
        .bind(key)
        .fetch_optional(&self.pool)
        .await?;

        let Some((saved_hash, status, body, created_at)) = row else {
            return Ok(IdempotencyHit::Miss);
        };
        if created_at < cutoff {
            return Ok(IdempotencyHit::Miss);
        }
        if saved_hash != req_hash {
            return Ok(IdempotencyHit::Conflict);
        }
        Ok(IdempotencyHit::Replay {
            status: status as u16,
            body,
        })
    }

    async fn save_idempotency(
        &self,
        session_id: SessionId,
        key: &str,
        req_hash: &[u8],
        status: u16,
        body: &str,
        now: Timestamp,
    ) -> Result<(), AppError> {
        sqlx::query(
            "INSERT OR REPLACE INTO idempotency_keys(session_id, key, request_hash, response_status, response_body, created_at) \
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(session_id.to_string())
        .bind(key)
        .bind(req_hash)
        .bind(status as i64)
        .bind(body)
        .bind(now.as_millisecond())
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}
