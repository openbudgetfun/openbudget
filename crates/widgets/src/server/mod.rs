//! The server's half: what an agent is told, what its widget has to pass, and
//! the widgets that ship with OpenBudget.

mod check;
mod guide;
mod sample;
mod starters;
mod words;

pub use check::Checked;
pub use check::check;
pub use check::check_against;
pub use check::everything_said;
pub use check::permissions_of;
pub use check::shape;
pub use check::sharing_problems;
pub use check::understood_by;
pub use guide::guide;
pub use sample::Sample;
pub use sample::sample;
pub use starters::STARTERS;
pub use starters::Starter;
pub use words::has_hidden;
pub use words::mentions;
pub use words::problems_in as word_problems;
pub use words::publisher_problem;
