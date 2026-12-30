//! Model selection, negotiation and generation policy. No tool execution.

mod cloud;
pub use cloud::{CloudRoute, Pricing};
mod generation;
pub use generation::{Diagnostics, Draft, Generation, LocalRoute, LocalRoutes, Task, Usage};

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct ModelId(String);

impl ModelId {
    pub fn parse(id: &str) -> Result<Self, Error> {
        if id.is_empty() || id.len() > 256 || id.trim() != id || id.chars().any(char::is_control) {
            return Err(Error::InvalidModel);
        }
        Ok(Self(id.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Mode {
    Native,
    JsonSchema,
    HostLed,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    InvalidModel,
    InvalidEndpoint,
    Transport,
    Status(u16),
    Oversized,
    InvalidResponse,
    Timeout,
    Cancelled,
    Busy,
    Unconfigured,
    InvalidInput,
    InvalidBudget,
    Refused,
    Truncated,
    Offline,
    ConsentRequired,
    SpendLimit,
    SecretUnavailable,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Probe {
    pub mode: Mode,
    pub attempts: u8,
    /// Sum over all attempts, absent when any request lacks usage.
    pub total_tokens: Option<u64>,
}

pub struct Attempt {
    pub matched: bool,
    pub total_tokens: Option<u64>,
}

/// The caller binds one local endpoint and one model for the entire probe.
pub async fn negotiate<F: Future<Output = Result<Attempt, Error>>>(
    mut send: impl FnMut(Mode) -> F,
) -> Result<Probe, Error> {
    let mut total = Some(0_u64);
    for (attempts, mode) in [(1, Mode::Native), (2, Mode::JsonSchema), (3, Mode::HostLed)] {
        let reply = send(mode).await?;
        total = total
            .zip(reply.total_tokens)
            .and_then(|(a, b)| a.checked_add(b));
        if reply.matched {
            return Ok(Probe {
                mode,
                attempts,
                total_tokens: total,
            });
        }
    }
    Err(Error::InvalidResponse)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manual_ids_are_exact_and_bounded() {
        assert_eq!(
            ModelId::parse("org/model:2").unwrap().as_str(),
            "org/model:2"
        );
        for id in ["", " a", "a\nb", &"x".repeat(257)] {
            assert_eq!(ModelId::parse(id), Err(Error::InvalidModel));
        }
    }
}
