pub mod term;
pub mod unify;
pub mod store;
pub mod rule;
pub mod history;
pub mod parser;
pub mod engine;
pub mod solver;

// Flat re-exports for the most common types
pub use term::{Term, VarId, ConstraintId};
pub use solver::CHRSolver;
pub use parser::ParseError;

/// Load CHR rules from a string literal into a solver at runtime.
///
/// ```rust
/// use chr_core::{CHRSolver, chr_rules};
/// let mut s = CHRSolver::new();
/// chr_rules!(s, "
///     leq(X, X) <=> true.
///     leq(X, Y), leq(Y, Z) ==> leq(X, Z).
/// ");
/// ```
#[macro_export]
macro_rules! chr_rules {
    ($solver:expr, $rules:literal) => {
        $solver.load_rules($rules).expect("CHR parse error")
    };
}