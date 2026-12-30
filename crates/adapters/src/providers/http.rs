use super::{Error, Job, Platform, Result};
use reqwest::{Response, StatusCode, header};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const MAX_BODY: usize = 16 * 1024 * 1024;

pub(super) fn now() -> Duration {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
}

fn deadline(response: &Response) -> Option<u64> {
    let start = now().as_secs();
    let minimum = match response.status() {
        StatusCode::TOO_MANY_REQUESTS => start + 61,
        _ => start + 1,
    };
    let supplied = response
        .headers()
        .get(header::RETRY_AFTER)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| {
            v.parse::<u64>()
                .ok()
                .map(|s| start.saturating_add(s).saturating_add(1))
                .or_else(|| {
                    httpdate::parse_http_date(v)
                        .ok()?
                        .duration_since(UNIX_EPOCH)
                        .ok()
                        .map(|t| t.as_secs())
                })
        });
    if response.status() == StatusCode::TOO_MANY_REQUESTS || supplied.is_some() {
        Some(
            minimum
                .max(supplied.unwrap_or_default())
                .min(i64::MAX as u64),
        )
    } else {
        None
    }
}

impl Job<'_> {
    async fn ready(&self) -> Result<()> {
        let until: Option<i64> =
            sqlx::query_scalar("SELECT retry_at FROM host_backoff WHERE platform=?")
                .bind(self.platform.name())
                .fetch_optional(&self.db.0)
                .await?;
        if let Some(time) = until
            && time > now().as_secs() as i64
        {
            return Err(Error::RetryAt(time as u64));
        }
        Ok(())
    }

    pub(super) async fn get(&self, path: &str) -> Result<String> {
        self.ready().await?;
        let (origin, accept) = match self.platform {
            Platform::Lichess => ("https://lichess.org", "application/x-ndjson"),
            Platform::ChessCom => ("https://api.chess.com", "application/json"),
        };
        #[cfg(any(test, feature = "loopback-tests"))]
        let origin = self.providers.origin.as_deref().unwrap_or(origin);
        let url = format!("{origin}{path}");
        for delay in [0, 500, 1500] {
            if delay > 0 {
                self.interruptible(tokio::time::sleep(Duration::from_millis(delay)))
                    .await?;
            }
            match self.request(&url, accept).await {
                Err(Error::Transport | Error::Status(500..=599)) if delay < 1500 => continue,
                result => return result,
            }
        }
        unreachable!()
    }

    async fn request(&self, url: &str, accept: &str) -> Result<String> {
        let request = self
            .providers
            .client
            .get(url)
            .header(header::ACCEPT, accept);
        let response = self
            .interruptible(request.send())
            .await?
            .map_err(|_| Error::Transport)?;
        if response.status() == StatusCode::OK {
            return self.interruptible(body(response)).await?;
        }
        if let Some(until) = deadline(&response) {
            sqlx::query(
                "INSERT INTO host_backoff VALUES(?,?) ON CONFLICT(platform)
                DO UPDATE SET retry_at=max(retry_at,excluded.retry_at)",
            )
            .bind(self.platform.name())
            .bind(until as i64)
            .execute(&self.db.0)
            .await?;
            return Err(Error::RetryAt(until));
        }
        Err(Error::Status(response.status().as_u16()))
    }
}

async fn body(mut response: Response) -> Result<String> {
    if response
        .content_length()
        .is_some_and(|size| size > MAX_BODY as u64)
    {
        return Err(Error::Limit);
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| Error::Transport)? {
        if bytes.len() + chunk.len() > MAX_BODY {
            return Err(Error::Limit);
        }
        bytes.extend_from_slice(&chunk);
    }
    String::from_utf8(bytes).map_err(|_| Error::InvalidResponse)
}
