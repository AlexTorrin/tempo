//! One job per tick. The caller owns persistence and the clock.

pub enum Outcome {
    Complete,
    More,
    Interrupted,
    RetryAt(i64),
    Failed,
}

pub struct Recurring<Id> {
    pub id: Id,
    pub interval_seconds: i64,
    pub failures: u8,
}

#[derive(Debug, PartialEq)]
pub struct Deadline {
    pub due: i64,
    pub failures: u8,
}

pub fn retry(now: i64, failures: u8) -> Deadline {
    let failures = failures.saturating_add(1).min(7);
    Deadline {
        due: now.saturating_add((60 << (failures - 1)).min(3600)),
        failures,
    }
}

impl<Id: Copy> Recurring<Id> {
    /// Leave interrupted work due, including when the dispatch future is dropped.
    pub async fn dispatch<T>(
        self,
        handler: impl AsyncFnOnce(Id) -> (Outcome, T),
        clock: impl FnOnce() -> i64,
    ) -> (Option<Deadline>, T) {
        let (outcome, result) = handler(self.id).await;
        (self.next(clock(), outcome), result)
    }

    fn next(self, now: i64, outcome: Outcome) -> Option<Deadline> {
        let (delay, failures) = match outcome {
            Outcome::Interrupted => return None,
            Outcome::Complete => (self.interval_seconds, 0),
            Outcome::More => (1, 0),
            Outcome::RetryAt(at) => (at.saturating_sub(now).max(1), self.failures),
            Outcome::Failed => return Some(retry(now, self.failures)),
        };
        Some(Deadline {
            due: now.saturating_add(delay),
            failures,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retry_is_bounded_and_success_resets_failures() {
        let next = |failures, outcome| {
            Recurring {
                id: (),
                interval_seconds: 900,
                failures,
            }
            .next(100, outcome)
        };
        assert_eq!(next(0, Outcome::Interrupted), None);
        assert_eq!(next(0, Outcome::Failed).unwrap().due, 160);
        assert_eq!(next(1, Outcome::Failed).unwrap().due, 220);
        assert_eq!(next(7, Outcome::Failed).unwrap().due, 3700);
        assert_eq!(next(7, Outcome::RetryAt(8000)).unwrap().due, 8000);
        assert_eq!(next(7, Outcome::More).unwrap().due, 101);
        assert_eq!(
            next(7, Outcome::Complete),
            Some(Deadline {
                due: 1000,
                failures: 0
            })
        );
    }
}
