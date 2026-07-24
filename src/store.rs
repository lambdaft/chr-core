use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use crate::term::{ConstraintId, Symbol, Term};

// ── Constraint entry ─────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct Constraint {
    pub id:      ConstraintId,
    pub functor: Symbol,
    pub arity:   usize,
    pub args:    Vec<Term>,
    pub alive:   bool,
}

impl Constraint {
    /// Format as `f(a, b, c)` for display / Python return values.
    pub fn to_display_string(&self, uf: &mut crate::unify::UnionFind) -> String {
        let derefed: Vec<Term> = self.args.iter().map(|a| uf.deref_fully(a)).collect();
        if derefed.is_empty() {
            self.functor.to_string()
        } else {
            let args_str: Vec<String> = derefed.iter().map(|t| t.to_string()).collect();
            format!("{}({})", self.functor, args_str.join(", "))
        }
    }
}

// ── Store snapshot for rollback ───────────────────────────────────────────────

/// Snapshot of which constraints were alive/dead at a given point.
/// Used to roll back the store when a rule application fails.
#[derive(Debug, Clone)]
pub struct StoreSnapshot {
    alive: HashMap<u64, bool>,
}

// ── ConstraintStore ──────────────────────────────────────────────────────────

/// The CHR constraint store:
///
/// * All constraints, keyed by their unique `ConstraintId`.
/// * An inverted index `(functor, arity) → [live ConstraintId]` for fast
///   head matching — this is the "first-argument indexing" from the K.U.Leuven
///   refined semantics paper.
/// * An **activation queue** (`VecDeque`) implementing the ω_r rule that only
///   one newly-added constraint is active at a time.
pub struct ConstraintStore {
    constraints:       HashMap<u64, Constraint>,
    /// (functor-string, arity) → vec of LIVE constraint ids
    index:             HashMap<(String, usize), Vec<u64>>,
    activation_queue:  VecDeque<u64>,
    next_id:           u64,
}

impl ConstraintStore {
    pub fn new() -> Self {
        ConstraintStore {
            constraints:      HashMap::new(),
            index:            HashMap::new(),
            activation_queue: VecDeque::new(),
            next_id:          0,
        }
    }

    // ── Mutation ─────────────────────────────────────────────────────────────

    /// Add a constraint for top-level `tell()` calls (FIFO).
    pub fn add(&mut self, functor: Symbol, args: Vec<Term>) -> ConstraintId {
        let id = ConstraintId(self.next_id);
        self.next_id += 1;
        let arity = args.len();
        let c = Constraint { id, functor: functor.clone(), arity, args, alive: true };
        self.constraints.insert(id.0, c);
        self.index.entry((functor.to_string(), arity)).or_default().push(id.0);
        self.activation_queue.push_back(id.0);
        id
    }

    /// Add a body constraint to the FRONT of the activation queue (LIFO).
    /// Body constraints must be processed depth-first so sub-computations
    /// finish before their results are consumed — this is the ω_r requirement.
    pub fn add_to_front(&mut self, functor: Symbol, args: Vec<Term>) -> ConstraintId {
        let id = ConstraintId(self.next_id);
        self.next_id += 1;
        let arity = args.len();
        let c = Constraint { id, functor: functor.clone(), arity, args, alive: true };
        self.constraints.insert(id.0, c);
        self.index.entry((functor.to_string(), arity)).or_default().push(id.0);
        self.activation_queue.push_front(id.0);
        id
    }

    /// Mark a constraint as dead (consumed by simplification or simpagation).
    /// Also removes it from the functor index so it won't appear in partner
    /// searches.
    pub fn kill(&mut self, id: ConstraintId) {
        if let Some(c) = self.constraints.get_mut(&id.0) {
            if !c.alive { return; }
            c.alive = false;
            let key = (c.functor.to_string(), c.arity);
            if let Some(v) = self.index.get_mut(&key) {
                v.retain(|&x| x != id.0);
            }
        }
    }

    // ── Queries ──────────────────────────────────────────────────────────────

    pub fn get(&self, id: ConstraintId) -> Option<&Constraint> {
        self.constraints.get(&id.0)
    }

    /// Return all live constraint ids with the given functor and arity.
    pub fn lookup(&self, functor: &str, arity: usize) -> Vec<ConstraintId> {
        self.index
            .get(&(functor.to_string(), arity))
            .map(|v| v.iter().map(|&id| ConstraintId(id)).collect())
            .unwrap_or_default()
    }

    /// Pop the next constraint to activate (ω_r activation queue).
    /// Skips any constraint that has already been killed.
    pub fn next_active(&mut self) -> Option<ConstraintId> {
        loop {
            match self.activation_queue.pop_front() {
                None => return None,
                Some(id) => {
                    if self.constraints.get(&id).map_or(false, |c| c.alive) {
                        return Some(ConstraintId(id));
                    }
                }
            }
        }
    }

    /// All live constraints (for inspection / Python `store()` call).
    pub fn live_constraints(&self) -> Vec<&Constraint> {
        let mut v: Vec<&Constraint> = self.constraints.values()
            .filter(|c| c.alive)
            .collect();
        // Sort by id for deterministic output
        v.sort_by_key(|c| c.id.0);
        v
    }

    // ── Snapshot / restore ────────────────────────────────────────────────────

    pub fn snapshot(&self) -> StoreSnapshot {
        let alive = self.constraints.iter().map(|(k, v)| (*k, v.alive)).collect();
        StoreSnapshot { alive }
    }

    /// Restore alive/dead status from a snapshot.
    /// Constraints added after the snapshot are NOT removed — their entries
    /// remain in `self.constraints` but are marked dead.  This is acceptable
    /// because the activation queue won't re-activate them after a failed
    /// attempt.
    pub fn restore(&mut self, snap: StoreSnapshot) {
        for (id, was_alive) in snap.alive {
            if let Some(c) = self.constraints.get_mut(&id) {
                let now_alive = c.alive;
                c.alive = was_alive;
                let key = (c.functor.to_string(), c.arity);
                if !was_alive && now_alive {
                    // Killed during the attempt; remove from index again
                    if let Some(v) = self.index.get_mut(&key) {
                        v.retain(|&x| x != id);
                    }
                } else if was_alive && !now_alive {
                    // Was alive in snapshot, got killed — add back to index
                    self.index.entry(key).or_default().push(id);
                }
            }
        }
    }

    pub fn reset(&mut self) {
        self.constraints.clear();
        self.index.clear();
        self.activation_queue.clear();
        self.next_id = 0;
    }
}