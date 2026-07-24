use std::collections::HashSet;
use crate::term::ConstraintId;

#[derive(Debug, Default, Clone)]
pub struct PropagationHistory {
    seen: HashSet<(usize, Vec<u64>)>,
}

impl PropagationHistory {
    pub fn new() -> Self { Self::default() }

    fn make_key(rule_id: usize, ids: &[ConstraintId]) -> (usize, Vec<u64>) {
        let mut k: Vec<u64> = ids.iter().map(|c| c.0).collect();
        k.sort_unstable();
        (rule_id, k)
    }

    pub fn already_fired(&self, rule_id: usize, ids: &[ConstraintId]) -> bool {
        self.seen.contains(&Self::make_key(rule_id, ids))
    }

    pub fn record(&mut self, rule_id: usize, ids: &[ConstraintId]) {
        self.seen.insert(Self::make_key(rule_id, ids));
    }

    pub fn purge_dead(&mut self, dead: ConstraintId) {
        self.seen.retain(|(_, ids)| !ids.contains(&dead.0));
    }

    pub fn reset(&mut self) { self.seen.clear(); }
}