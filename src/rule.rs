use std::sync::Arc;
use crate::term::{Term, Symbol, VarId};

#[derive(Debug, Clone, PartialEq)]
pub enum RuleKind { Simplification, Propagation, Simpagation }

#[derive(Debug, Clone)]
pub struct HeadPattern { pub functor: Symbol, pub arity: usize, pub args: Vec<Term> }

#[derive(Debug, Clone)]
pub enum Guard { True, Unify(Term, Term), And(Box<Guard>, Box<Guard>) }

impl Guard {
    pub fn shift_vars(&self, offset: VarId) -> Self {
        match self {
            Guard::True => Guard::True,
            Guard::Unify(t1, t2) => Guard::Unify(t1.shift_vars(offset), t2.shift_vars(offset)),
            Guard::And(g1, g2) => Guard::And(
                Box::new(g1.shift_vars(offset)),
                Box::new(g2.shift_vars(offset)),
            ),
        }
    }
}

#[derive(Debug, Clone)]
pub enum BodyItem { Constraint(Symbol, Vec<Term>), True }

#[derive(Debug, Clone)]
pub struct CHRRule {
    pub name:          Option<String>,
    pub id:            usize,
    pub kind:          RuleKind,
    pub kept_heads:    Vec<HeadPattern>,
    pub removed_heads: Vec<HeadPattern>,
    pub guard:         Guard,
    pub body:          Vec<BodyItem>,
}

impl CHRRule {
    pub fn head_count(&self) -> usize { self.kept_heads.len() + self.removed_heads.len() }

    /// All head patterns in order: kept first, then removed.
    pub fn all_heads(&self) -> Vec<&HeadPattern> {
        self.kept_heads.iter().chain(self.removed_heads.iter()).collect()
    }

    /// Number of unique template variables across the entire rule.
    pub fn n_template_vars(&self) -> usize {
        let mut max: Option<VarId> = None;
        let update = |m: &mut Option<VarId>, v: VarId| {
            *m = Some(m.map_or(v, |cur| cur.max(v)));
        };
        for hp in self.kept_heads.iter().chain(self.removed_heads.iter()) {
            for t in &hp.args { if let Some(v) = t.max_var() { update(&mut max, v); } }
        }
        for bi in &self.body {
            if let BodyItem::Constraint(_, args) = bi {
                for t in args { if let Some(v) = t.max_var() { update(&mut max, v); } }
            }
        }
        match &self.guard {
            Guard::Unify(t1, t2) => {
                if let Some(v) = t1.max_var() { update(&mut max, v); }
                if let Some(v) = t2.max_var() { update(&mut max, v); }
            }
            _ => {}
        }
        max.map_or(0, |v| v as usize + 1)
    }

    /// Produce a copy of this rule with all VarIds shifted by `offset`.
    pub fn instantiate(&self, offset: VarId) -> CHRRule {
        let shift_hp = |hp: &HeadPattern| HeadPattern {
            functor: hp.functor.clone(),
            arity:   hp.arity,
            args:    hp.args.iter().map(|t| t.shift_vars(offset)).collect(),
        };
        let shift_body = |bi: &BodyItem| match bi {
            BodyItem::True => BodyItem::True,
            BodyItem::Constraint(f, args) =>
                BodyItem::Constraint(f.clone(), args.iter().map(|t| t.shift_vars(offset)).collect()),
        };
        CHRRule {
            name:          self.name.clone(),
            id:            self.id,
            kind:          self.kind.clone(),
            kept_heads:    self.kept_heads.iter().map(shift_hp).collect(),
            removed_heads: self.removed_heads.iter().map(shift_hp).collect(),
            guard:         self.guard.shift_vars(offset),
            body:          self.body.iter().map(shift_body).collect(),
        }
    }
}