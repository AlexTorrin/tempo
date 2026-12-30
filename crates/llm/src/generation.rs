use crate::{Error, Mode, ModelId};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Task {
    Explain,
    Summarize,
}

pub struct LocalRoute {
    pub model: ModelId,
    pub mode: Mode,
    pub max_tokens: u16,
}

#[derive(Default)]
pub struct LocalRoutes {
    pub explain: Option<LocalRoute>,
    pub summarize: Option<LocalRoute>,
}

impl LocalRoutes {
    pub fn resolve(&self, task: Task, context: &str) -> Result<&LocalRoute, Error> {
        let route = match task {
            Task::Explain => &self.explain,
            Task::Summarize => &self.summarize,
        }
        .as_ref()
        .ok_or(Error::Unconfigured)?;
        if !(1..=1024).contains(&route.max_tokens) {
            return Err(Error::InvalidBudget);
        }
        if context.len() > 16 * 1024 || context.trim().is_empty() {
            return Err(Error::InvalidInput);
        }
        Ok(route)
    }
}

impl Mode {
    pub fn fallback(self) -> Option<Self> {
        match self {
            Self::Native => Some(Self::JsonSchema),
            Self::JsonSchema => Some(Self::HostLed),
            Self::HostLed => None,
        }
    }
}

/// Untrusted model prose. Deliberately excluded from diagnostics and Debug.
pub struct Draft(String);

impl Draft {
    pub fn parse(text: &str) -> Option<Self> {
        (text.len() <= 8192 && !text.trim().is_empty() && !text.contains('\0'))
            .then(|| Self(text.trim().to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Usage {
    pub mode: Mode,
    pub total_tokens: Option<u64>,
}

#[derive(Debug)]
pub struct Diagnostics {
    pub task: Task,
    pub elapsed: Duration,
    pub attempts: Vec<Usage>,
    pub outcome: Result<(), Error>,
}

impl Diagnostics {
    pub fn total_tokens(&self) -> Option<u64> {
        self.attempts
            .iter()
            .try_fold(0_u64, |sum, usage| sum.checked_add(usage.total_tokens?))
    }
}

pub struct Generation {
    pub draft: Option<Draft>,
    pub diagnostics: Diagnostics,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_implicit_route_or_unbounded_generation() {
        let mut routes = LocalRoutes {
            explain: Some(LocalRoute {
                model: ModelId::parse("local").unwrap(),
                mode: Mode::Native,
                max_tokens: 1024,
            }),
            summarize: None,
        };
        assert_eq!(
            routes.resolve(Task::Summarize, "facts").err(),
            Some(Error::Unconfigured)
        );
        assert!(routes.resolve(Task::Explain, &"a".repeat(16384)).is_ok());
        for context in ["  ", &"ф".repeat(8193)] {
            assert_eq!(
                routes.resolve(Task::Explain, context).err(),
                Some(Error::InvalidInput)
            );
        }
        for limit in [0, 1025] {
            routes.explain.as_mut().unwrap().max_tokens = limit;
            assert_eq!(
                routes.resolve(Task::Explain, "facts").err(),
                Some(Error::InvalidBudget)
            );
        }
        assert!(Draft::parse(&"a".repeat(8193)).is_none());
        assert!(Draft::parse("x\0").is_none());
    }
}
