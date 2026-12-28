//! What a building or a unit costs, and how a side pays for it bit by bit.

use std::num::NonZeroU16;

use serde::Deserialize;

use crate::simulation::STEPS_PER_SECOND;
use crate::status::{ProductStatus, Progress};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Price {
    /// In credits
    pub(crate) cost: NonZeroU16,
    /// Time of the work if the credits last and power is not short.
    pub(crate) seconds: NonZeroU16,
}

impl Price {
    pub fn cost(self) -> u32 {
        self.cost.get().into()
    }

    /// Number of steps that the work takes.
    pub fn steps(self) -> u32 {
        u32::from(self.seconds.get()) * STEPS_PER_SECOND
    }

    /// Part of the cost that is due after this number of steps. It grows evenly.
    pub(crate) fn paid_after(self, steps: u32) -> u32 {
        let paid = u64::from(self.cost()) * u64::from(steps) / u64::from(self.steps());
        // Not more than the cost, because the work ends after its last step.
        paid as u32
    }

    /// Payment for the step that follows after this number of steps.
    fn due_after(self, steps: u32) -> u32 {
        self.paid_after(steps + 1) - self.paid_after(steps)
    }

    /// Status of unfinished work after this number of steps.
    pub(crate) fn status_after(self, steps: u32, credits: u32) -> ProductStatus {
        let progress = Progress {
            steps,
            total: self.steps(),
        };
        if credits < self.due_after(steps) {
            ProductStatus::OutOfCredits(progress)
        } else {
            ProductStatus::InWork(progress)
        }
    }

    /// Pays for the next step and counts it as finished. Nothing happens while the credits run short.
    pub(crate) fn pay_step(self, steps: &mut u32, credits: &mut u32) {
        let due = self.due_after(*steps);
        if *credits >= due {
            *credits -= due;
            *steps += 1;
        }
    }
}
