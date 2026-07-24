use std::sync::Arc;
use crate::term::{ConstraintId, Symbol, Term, VarId};
use crate::unify::{UnionFind, unify};
use crate::store::ConstraintStore;
use crate::rule::{BodyItem, CHRRule, Guard, RuleKind};
use crate::history::PropagationHistory;

pub struct Engine {
    pub store:   ConstraintStore,
    pub rules:   Vec<CHRRule>,
    pub history: PropagationHistory,
    pub uf:      UnionFind,
    pub trace:   bool,
}

impl Engine {
    pub fn new() -> Self {
        Engine {
            store:   ConstraintStore::new(),
            rules:   Vec::new(),
            history: PropagationHistory::new(),
            uf:      UnionFind::new(),
            trace:   false,
        }
    }

    pub fn add_rule(&mut self, mut rule: CHRRule) {
        rule.id = self.rules.len();
        self.rules.push(rule);
    }

    /// Post a new constraint and return its id.
    pub fn tell(&mut self, functor: &str, args: Vec<Term>) -> ConstraintId {
        self.store.add(Arc::from(functor), args)
    }

    /// Run until fixpoint (no more active constraints).
    pub fn run(&mut self) {
        while let Some(active_id) = self.store.next_active() {
            self.activate(active_id);
        }
    }

    /// Process one active constraint: try every rule in registration order.
    fn activate(&mut self, active_id: ConstraintId) {
        for rule_idx in 0..self.rules.len() {
            // Stop if the active constraint was killed by a previous rule
            if !self.store.get(active_id).map_or(false, |c| c.alive) { break; }
            self.try_rule(active_id, rule_idx);
        }
    }

    /// Try to apply `rule` using `active_id` at every matching head position.
    fn try_rule(&mut self, active_id: ConstraintId, rule_idx: usize) {
        let rule = self.rules[rule_idx].clone();
        let n = rule.head_count();

        for active_pos in 0..n {
            // Early exit if constraint died
            if !self.store.get(active_id).map_or(false, |c| c.alive) { return; }

            // Quick functor/arity filter before touching the UF
            let head_pat = &rule.all_heads()[active_pos];
            let ok = self.store.get(active_id).map_or(false, |c| {
                c.functor.as_ref() == head_pat.functor.as_ref() && c.arity == head_pat.arity
            });
            if !ok { continue; }

            // Allocate template slot (will be filled by selected[active_pos] = active_id)
            let mut selected: Vec<Option<ConstraintId>> = vec![None; n];
            selected[active_pos] = Some(active_id);

            self.search_and_apply(active_id, active_pos, rule_idx, &rule, &mut selected);
        }
    }

    /// Recursively fill remaining head positions from the store, then attempt
    /// to apply the rule when all positions are filled.
    fn search_and_apply(
        &mut self,
        active_id: ConstraintId,
        active_pos: usize,
        rule_idx:  usize,
        rule:      &CHRRule,
        selected:  &mut Vec<Option<ConstraintId>>,
    ) {
        // Find the next unfilled position
        let next_pos = match selected.iter().position(|s| s.is_none()) {
            None => {
                // All positions filled → attempt application
                let head_ids: Vec<ConstraintId> =
                    selected.iter().map(|s| s.unwrap()).collect();
                self.instantiate_and_apply(rule_idx, rule, &head_ids);
                return;
            }
            Some(p) => p,
        };

        let head_pat = rule.all_heads()[next_pos].clone();
        let candidates = self.store.lookup(&head_pat.functor, head_pat.arity);

        for candidate_id in candidates {
            if candidate_id == active_id { continue; }
            if selected.iter().any(|s| *s == Some(candidate_id)) { continue; }

            selected[next_pos] = Some(candidate_id);
            self.search_and_apply(active_id, active_pos, rule_idx, rule, selected);
            selected[next_pos] = None;
        }
    }

    /// Instantiate the rule template with fresh variables, then try to apply it
    /// to the given head constraints.  Rolls back on any failure.
    fn instantiate_and_apply(
        &mut self,
        rule_idx: usize,
        rule:     &CHRRule,
        head_ids: &[ConstraintId],
    ) {
        let snap_uf    = self.uf.snapshot();
        let snap_store = self.store.snapshot();

        // Allocate fresh variables for the rule instance
        let n_vars = rule.n_template_vars();
        let offset = self.uf.next_var;
        for _ in 0..n_vars { self.uf.fresh_var(); }

        let inst = rule.instantiate(offset);

        if !self.attempt_apply(rule_idx, &inst, head_ids) {
            self.uf.restore(snap_uf);
            self.store.restore(snap_store);
        }
    }

    /// Try to unify heads, check guard, check history, and fire the rule.
    /// Returns `true` iff the rule fired.  Does NOT roll back on failure —
    /// that is the caller's responsibility.
    fn attempt_apply(
        &mut self,
        rule_idx: usize,
        rule:     &CHRRule,
        head_ids: &[ConstraintId],
    ) -> bool {
        // Verify all head constraints are still alive
        for &id in head_ids {
            if !self.store.get(id).map_or(false, |c| c.alive) { return false; }
        }

        // Unify each head pattern with the actual constraint args
        let all_pats: Vec<_> = rule.all_heads().into_iter().cloned().collect();
        for (i, &id) in head_ids.iter().enumerate() {
            let actual_args: Vec<Term> =
                self.store.get(id).unwrap().args.clone();
            for (pattern, actual) in all_pats[i].args.iter().zip(actual_args.iter()) {
                if !unify(pattern, actual, &mut self.uf) { return false; }
            }
        }

        // Evaluate guard
        let guard = rule.guard.clone();
        if !self.eval_guard(&guard) { return false; }

        // Propagation history check (only for propagation rules)
        if rule.kind == RuleKind::Propagation {
            if self.history.already_fired(rule_idx, head_ids) { return false; }
            self.history.record(rule_idx, head_ids);
        }

        // Kill the removed-head constraints
        let n_kept = rule.kept_heads.len();
        for &id in &head_ids[n_kept..] {
            self.store.kill(id);
            self.history.purge_dead(id);
        }

        // Collect body constraints, then push in REVERSE order to the front of
        // the activation stack so they are processed left-to-right (ω_r rule).
        let body = rule.body.clone();
        let mut body_items: Vec<(std::sync::Arc<str>, Vec<Term>)> = Vec::new();
        for item in &body {
            if let BodyItem::Constraint(functor, args) = item {
                let inst_args: Vec<Term> = args.iter().map(|t| self.uf.deref_fully(t)).collect();
                body_items.push((functor.clone(), inst_args));
            }
        }
        // Reverse push → first body item ends up on top of the stack
        for (functor, args) in body_items.into_iter().rev() {
            self.store.add_to_front(functor, args);
        }

        if self.trace {
            eprintln!(
                "[CHR] {:?} fired on {:?}",
                rule.name.as_deref().unwrap_or("(anon)"),
                head_ids
            );
        }

        true
    }

    fn eval_guard(&mut self, guard: &Guard) -> bool {
        match guard {
            Guard::True           => true,
            Guard::Unify(t1, t2) => {
                let t1 = t1.clone();
                let t2 = t2.clone();
                unify(&t1, &t2, &mut self.uf)
            }
            Guard::And(g1, g2) => {
                let g1 = *g1.clone();
                let g2 = *g2.clone();
                self.eval_guard(&g1) && self.eval_guard(&g2)
            }
        }
    }

    // ── Inspection ────────────────────────────────────────────────────────────

    pub fn store_as_strings(&mut self) -> Vec<String> {
        let constraints: Vec<_> = self.store.live_constraints()
            .into_iter().cloned().collect();
        constraints.iter()
            .map(|c| c.to_display_string(&mut self.uf))
            .collect()
    }

    pub fn reset(&mut self) {
        self.store.reset();
        self.history.reset();
        // Keep rules and uf variable allocations for reuse
    }
}