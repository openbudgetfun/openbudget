//! The Money guide eval: golden questions, seeded fixtures, the
//! deterministic grader and the report. CI replays recorded model turns
//! through the real guide turn; [`live`] asks the real model, by hand.

pub mod fixtures;
pub mod golden;
pub mod grader;
pub mod harness;
mod live;
pub mod report;
pub mod strict;
