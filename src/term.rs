use std::fmt;
use std::sync::Arc;

/// Interned, cheap-to-clone functor name
pub type Symbol = Arc<str>;

/// Template variable id within a rule definition.
/// When a rule fires, each VarId is shifted by an offset to produce a fresh
/// logical variable unique to that particular application.
pub type VarId = u32;

/// Globally unique handle for a constraint in the store.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ConstraintId(pub u64);

/// The term language — CHR constraint domain C.
///
/// V1 supports atoms, integers, floats, compound terms, and logical variables.
/// Logical lists are encoded as `Compound(".", [head, tail])` if ever needed,
/// but for now compound terms cover every use-case in the fibonacci test.
#[derive(Debug, Clone, PartialEq)]
pub enum Term {
    /// Logical variable (unbound or bound via UnionFind)
    Var(VarId),
    /// Ground atom:  `z`, `true`, `foo`
    Atom(Symbol),
    /// Ground integer
    Int(i64),
    /// Ground float
    Float(f64),
    /// Compound:  `s(X)`,  `fib(N, F)`,  `plus(A, B, C)`
    Compound(Symbol, Vec<Term>),
}

impl Term {
    pub fn atom(s: &str) -> Self { Term::Atom(Arc::from(s)) }
    pub fn int(n: i64)   -> Self { Term::Int(n) }
    pub fn var(id: VarId) -> Self { Term::Var(id) }

    pub fn compound(f: &str, args: Vec<Term>) -> Self {
        Term::Compound(Arc::from(f), args)
    }

    /// Shift every VarId in the term by `offset`.
    /// Used to instantiate a rule template with fresh variable ids.
    pub fn shift_vars(&self, offset: VarId) -> Self {
        match self {
            Term::Var(v)           => Term::Var(v + offset),
            Term::Compound(f, args) => {
                let new_args = args.iter().map(|a| a.shift_vars(offset)).collect();
                Term::Compound(f.clone(), new_args)
            }
            other => other.clone(),
        }
    }

    /// Walk the term and return the largest VarId contained, if any.
    pub fn max_var(&self) -> Option<VarId> {
        match self {
            Term::Var(v)           => Some(*v),
            Term::Compound(_, args) => args.iter().filter_map(|a| a.max_var()).max(),
            _                      => None,
        }
    }
}

impl fmt::Display for Term {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Term::Var(v)  => write!(f, "_V{}", v),
            Term::Atom(a) => write!(f, "{}", a),
            Term::Int(n)  => write!(f, "{}", n),
            Term::Float(fl) => write!(f, "{}", fl),
            Term::Compound(func, args) if args.is_empty() => write!(f, "{}", func),
            Term::Compound(func, args) => {
                write!(f, "{}(", func)?;
                for (i, a) in args.iter().enumerate() {
                    if i > 0 { write!(f, ", ")?; }
                    write!(f, "{}", a)?;
                }
                write!(f, ")")
            }
        }
    }
}