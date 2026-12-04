//! Account products, debt terms and payoff arithmetic for OpenBudget.
//!
//! Pure and exact: every amount is an integer in one currency's minor
//! units, every rate is in basis points, and nothing here reads a clock,
//! a network or a budget. The app and the agent's evals share it.

pub mod adapt;
pub mod help;
pub mod mileage;
pub mod plan;
pub mod product;

pub use plan::Debt;
pub use plan::FinalPayment;
pub use plan::Plan;
pub use plan::Promo;
pub use plan::Repayment;
pub use plan::Strategy;
pub use product::Charge;
pub use product::Family;
pub use product::Field;
pub use product::Kind;
pub use product::Product;
