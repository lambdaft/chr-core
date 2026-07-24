use std::sync::Arc;
use crate::engine::Engine;
use crate::parser::{parse_rules, parse_single_constraint, ParseError};
use crate::rule::CHRRule;
use crate::term::{Term, VarId};

pub struct CHRSolver {
    pub(crate) engine: Engine,
}

impl Default for CHRSolver {
    fn default() -> Self { Self::new() }
}

impl CHRSolver {
    pub fn new() -> Self { CHRSolver { engine: Engine::new() } }

    /// Load rules from a CHR DSL string.
    /// Rules are appended; existing rules are kept.
    pub fn load_rules(&mut self, dsl: &str) -> Result<(), ParseError> {
        for rule in parse_rules(dsl)? { self.engine.add_rule(rule); }
        Ok(())
    }

    /// Add a pre-built CHRRule directly.
    pub fn add_rule(&mut self, rule: CHRRule) { self.engine.add_rule(rule); }

    /// Post a constraint by functor + arg Vec.
    pub fn tell(&mut self, functor: &str, args: Vec<Term>) {
        self.engine.tell(functor, args);
    }

    /// Post a constraint from a string like `"fib(s(z), X)"`.
    pub fn tell_str(&mut self, src: &str) -> Result<(), ParseError> {
        let (f, args) = parse_single_constraint(src)?;
        self.engine.store.add(f, args);
        Ok(())
    }

    /// Internal: post a constraint given a pre-parsed functor + args (used by chr-py).
    pub fn tell_parsed(&mut self, functor: Arc<str>, args: Vec<Term>) {
        self.engine.store.add(functor, args);
    }

    /// Allocate a fresh unbound logical variable and return its id.
    /// Use `Term::var(id)` to embed it in a constraint.
    pub fn fresh_var(&mut self) -> VarId { self.engine.uf.fresh_var() }

    /// Fully dereference a variable: returns its bound value, or `Term::Var(id)`
    /// if still unbound.
    pub fn get_value(&mut self, var_id: VarId) -> Term {
        self.engine.uf.deref_fully(&Term::Var(var_id))
    }

    /// Run the engine until fixpoint.
    pub fn run(&mut self) { self.engine.run(); }

    /// Return all live constraints as display strings.
    pub fn store(&mut self) -> Vec<String> { self.engine.store_as_strings() }

    /// Enable or disable per-rule trace output to stderr.
    pub fn set_trace(&mut self, on: bool) { self.engine.trace = on; }

    /// Clear the constraint store and propagation history; keep rules.
    pub fn reset(&mut self) { self.engine.reset(); }
}