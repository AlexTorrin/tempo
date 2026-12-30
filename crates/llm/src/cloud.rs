use crate::{Error, ModelId};

/// Upper rates in USD per million tokens, expressed in thousandths of a dollar
/// (equivalently, nanodollars per token). Include all applicable surcharges.
#[derive(Clone, Copy)]
pub struct Pricing {
    pub input: u32,
    pub output: u32,
    /// Full model context window, an upper bound on billed prompt tokens.
    pub window: u32,
}

impl Pricing {
    pub fn cost_nano_usd(self, input: u64, output: u64) -> Option<u64> {
        input
            .checked_mul(self.input.into())?
            .checked_add(output.checked_mul(self.output.into())?)
    }
}

pub struct CloudRoute {
    pub model: ModelId,
    pub max_tokens: u16,
    pub pricing: Pricing,
}

impl CloudRoute {
    pub fn reservation(&self) -> Result<u64, Error> {
        let p = self.pricing;
        if p.input == 0 || p.output == 0 || p.window == 0 || !(1..=1024).contains(&self.max_tokens)
        {
            return Err(Error::InvalidBudget);
        }
        p.cost_nano_usd(p.window.into(), self.max_tokens.into())
            .ok_or(Error::InvalidBudget)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_rates_and_overflow_never_authorize_spending() {
        let mut route = CloudRoute {
            model: ModelId::parse("fixture").unwrap(),
            max_tokens: 1024,
            pricing: Pricing {
                input: 0,
                output: 100,
                window: 4096,
            },
        };
        assert_eq!(route.reservation(), Err(Error::InvalidBudget));
        route.pricing.input = 10;
        assert_eq!(route.reservation(), Ok(143360));
        assert_eq!(route.pricing.cost_nano_usd(u64::MAX, 1), None);
        route.pricing = Pricing {
            input: u32::MAX,
            output: u32::MAX,
            window: u32::MAX,
        };
        assert_eq!(route.reservation(), Err(Error::InvalidBudget));
    }
}
