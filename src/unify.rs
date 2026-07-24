use std::collections::HashMap;
use crate::term::{Term, VarId};

// ── Trail entry ──────────────────────────────────────────────────────────────

/// Records every binding made so we can undo them on backtrack.
#[derive(Debug, Clone)]
enum TrailEntry {
    Bind(VarId),
}

// ── Snapshot ─────────────────────────────────────────────────────────────────

/// Lightweight snapshot of the UnionFind state.
/// Restoring it rolls back all bindings and variable allocations made after
/// the snapshot was taken.
#[derive(Debug, Clone, Copy)]
pub struct Snapshot {
    pub next_var:  VarId,
    pub trail_len: usize,
}

// ── UnionFind ────────────────────────────────────────────────────────────────

/// Path-compressed, union-by-rank Union-Find with a binding store.
///
/// Every logical variable is represented by an integer VarId.  Variables are
/// allocated monotonically via `fresh_var()`.  `find()` returns the canonical
/// representative of a variable's equivalence class.  `binding` maps canonical
/// roots to the `Term` they are bound to (if any).
#[derive(Debug, Clone)]
pub struct UnionFind {
    parent:   Vec<VarId>,   // parent[v] = v  ⟹  v is a root
    rank:     Vec<u8>,
    binding:  HashMap<VarId, Term>,
    trail:    Vec<TrailEntry>,
    pub next_var: VarId,
}

impl UnionFind {
    pub fn new() -> Self {
        UnionFind {
            parent:   Vec::new(),
            rank:     Vec::new(),
            binding:  HashMap::new(),
            trail:    Vec::new(),
            next_var: 0,
        }
    }

    /// Allocate a fresh unbound logical variable and return its id.
    pub fn fresh_var(&mut self) -> VarId {
        let v = self.next_var;
        self.next_var += 1;
        self.parent.push(v);
        self.rank.push(0);
        v
    }

    /// Path-compressed find: returns the canonical root of `v`.
    pub fn find(&mut self, mut v: VarId) -> VarId {
        while self.parent[v as usize] != v {
            // Path halving (one step of compression)
            let grandparent = self.parent[self.parent[v as usize] as usize];
            self.parent[v as usize] = grandparent;
            v = grandparent;
        }
        v
    }

    /// Walk a single level: dereference `term` if it is a bound variable.
    /// Does NOT recurse into compound arguments.
    pub fn deref_shallow(&mut self, term: &Term) -> Term {
        match term {
            Term::Var(v) => {
                let root = self.find(*v);
                match self.binding.get(&root).cloned() {
                    Some(bound) => self.deref_shallow(&bound),
                    None        => Term::Var(root),
                }
            }
            other => other.clone(),
        }
    }

    /// Fully dereference a term: follows all variable chains and recurses into
    /// compound arguments.  Unbound variables become `Var(canonical_root)`.
    pub fn deref_fully(&mut self, term: &Term) -> Term {
        match term {
            Term::Var(v) => {
                let root = self.find(*v);
                match self.binding.get(&root).cloned() {
                    Some(bound) => self.deref_fully(&bound),
                    None        => Term::Var(root),
                }
            }
            Term::Compound(f, args) => {
                let new_args = args.iter().map(|a| self.deref_fully(a)).collect();
                Term::Compound(f.clone(), new_args)
            }
            other => other.clone(),
        }
    }

    /// Occurs check: does variable `v` appear (transitively) in `term`?
    fn occurs_in(&mut self, v: VarId, term: &Term) -> bool {
        match term {
            Term::Var(u) => {
                let root = self.find(*u);
                if root == v { return true; }
                match self.binding.get(&root).cloned() {
                    Some(bound) => self.occurs_in(v, &bound),
                    None        => false,
                }
            }
            Term::Compound(_, args) => args.iter().any(|a| self.occurs_in(v, a)),
            _ => false,
        }
    }

    /// Bind variable `v` to `term`, recording the action on the trail.
    /// Returns `false` (silently skip) if the occurs check fires or the root
    /// is already bound to an incompatible term.
    fn bind(&mut self, v: VarId, term: Term) -> bool {
        let root = self.find(v);
        // Don't bind a variable to itself
        if let Term::Var(u) = &term {
            if self.find(*u) == root { return true; }
        }
        // Occurs check
        if self.occurs_in(root, &term) { return false; }
        // Commit
        self.trail.push(TrailEntry::Bind(root));
        self.binding.insert(root, term);
        true
    }

    // ── Snapshot / restore ───────────────────────────────────────────────────

    pub fn snapshot(&self) -> Snapshot {
        Snapshot { next_var: self.next_var, trail_len: self.trail.len() }
    }

    /// Undo all bindings recorded after `snap` and free all variables
    /// allocated after `snap`.
    pub fn restore(&mut self, snap: Snapshot) {
        // Undo bindings in reverse trail order
        while self.trail.len() > snap.trail_len {
            match self.trail.pop().unwrap() {
                TrailEntry::Bind(v) => { self.binding.remove(&v); }
            }
        }
        // Free freshly allocated variables
        self.next_var = snap.next_var;
        self.parent.truncate(snap.next_var as usize);
        self.rank.truncate(snap.next_var as usize);
    }
}

// ── Public unify entry point ─────────────────────────────────────────────────

/// Unify `t1` and `t2` under the given bindings.
///
/// Returns `true` on success (bindings updated in place).
/// Returns `false` on failure (caller must restore snapshot if needed).
pub fn unify(t1: &Term, t2: &Term, uf: &mut UnionFind) -> bool {
    // Fully dereference both sides first
    let t1 = uf.deref_shallow(t1);
    let t2 = uf.deref_shallow(t2);

    match (t1, t2) {
        // Two variables — union them
        (Term::Var(v1), Term::Var(v2)) => {
            let r1 = uf.find(v1);
            let r2 = uf.find(v2);
            if r1 == r2 { return true; }
            // Union by rank
            match uf.rank[r1 as usize].cmp(&uf.rank[r2 as usize]) {
                std::cmp::Ordering::Less    => uf.bind(r1, Term::Var(r2)),
                std::cmp::Ordering::Greater => uf.bind(r2, Term::Var(r1)),
                std::cmp::Ordering::Equal   => {
                    uf.rank[r1 as usize] += 1;
                    uf.bind(r2, Term::Var(r1))
                }
            }
        }
        // Variable on the left
        (Term::Var(v), t)  => uf.bind(v, t),
        // Variable on the right
        (t, Term::Var(v))  => uf.bind(v, t),
        // Ground atoms
        (Term::Atom(a1), Term::Atom(a2)) => a1 == a2,
        // Integers
        (Term::Int(i1), Term::Int(i2))   => i1 == i2,
        // Floats (exact bit equality for ground terms)
        (Term::Float(f1), Term::Float(f2)) => f1.to_bits() == f2.to_bits(),
        // Compounds: functor + arity must match, then recurse
        (Term::Compound(f1, args1), Term::Compound(f2, args2)) => {
            if f1 != f2 || args1.len() != args2.len() { return false; }
            let pairs: Vec<_> = args1.into_iter().zip(args2.into_iter()).collect();
            for (a1, a2) in pairs {
                if !unify(&a1, &a2, uf) { return false; }
            }
            true
        }
        // Any other mismatch
        _ => false,
    }
}