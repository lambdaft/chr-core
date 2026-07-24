/// Hand-written recursive-descent parser for the CHR string DSL.
///
/// Grammar:
///   program      ::= rule* EOF
///   rule         ::= (name '@')? simpagation_heads rule_op guard_body '.'
///   simpagation_heads ::= constraint_list '\' constraint_list
///                       | constraint_list
///   rule_op      ::= '<=>' | '==>'
///   guard_body   ::= guard '|' body | body
///   guard        ::= term_expr (',' term_expr)*
///   body         ::= 'true' | constraint_list
///   constraint_list ::= constraint (',' constraint)*
///   constraint   ::= IDENT '(' term (',' term)* ')' | IDENT
///   term         ::= VAR | ATOM | INT | compound
///   compound     ::= ATOM '(' term (',' term)* ')'
///
///   VAR   = starts with uppercase letter or '_'
///   IDENT = starts with lowercase letter
use std::collections::HashMap;
use std::sync::Arc;
use crate::term::{Term, Symbol, VarId};
use crate::rule::{BodyItem, CHRRule, Guard, HeadPattern, RuleKind};

// ── Lexer ─────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Ident(String),   // lowercase-starting word
    Var(String),     // uppercase or _ starting word
    Int(i64),
    Float(f64),
    LParen, RParen,
    Comma,
    Dot,
    At,
    Pipe,
    Backslash,
    ArrowSimp,  // <=>
    ArrowProp,  // ==>
    Eof,
}

fn tokenize(src: &str) -> Vec<Tok> {
    let mut toks = Vec::new();
    let chars: Vec<char> = src.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            ' ' | '\t' | '\n' | '\r' => { i += 1; }
            '%' => { while i < chars.len() && chars[i] != '\n' { i += 1; } }
            '/' if i + 1 < chars.len() && chars[i+1] == '/' => {
                while i < chars.len() && chars[i] != '\n' { i += 1; }
            }
            '(' => { toks.push(Tok::LParen);    i += 1; }
            ')' => { toks.push(Tok::RParen);    i += 1; }
            ',' => { toks.push(Tok::Comma);     i += 1; }
            '.' => { toks.push(Tok::Dot);       i += 1; }
            '@' => { toks.push(Tok::At);        i += 1; }
            '|' => { toks.push(Tok::Pipe);      i += 1; }
            '\\' => { toks.push(Tok::Backslash); i += 1; }
            '<' if i + 2 < chars.len() && chars[i+1] == '=' && chars[i+2] == '>' => {
                toks.push(Tok::ArrowSimp); i += 3;
            }
            '=' if i + 2 < chars.len() && chars[i+1] == '=' && chars[i+2] == '>' => {
                toks.push(Tok::ArrowProp); i += 3;
            }
            c if c.is_ascii_digit() || (c == '-' && i+1 < chars.len() && chars[i+1].is_ascii_digit()) => {
                let neg = c == '-';
                if neg { i += 1; }
                let start = i;
                while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') { i += 1; }
                let s: String = chars[start..i].iter().collect();
                if s.contains('.') {
                    let v: f64 = s.parse().unwrap_or(0.0);
                    toks.push(Tok::Float(if neg { -v } else { v }));
                } else {
                    let v: i64 = s.parse().unwrap_or(0);
                    toks.push(Tok::Int(if neg { -v } else { v }));
                }
            }
            c if c.is_alphabetic() || c == '_' => {
                let start = i;
                while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') { i += 1; }
                let word: String = chars[start..i].iter().collect();
                if word.starts_with(|c: char| c.is_uppercase()) || word == "_" {
                    toks.push(Tok::Var(word));
                } else {
                    toks.push(Tok::Ident(word));
                }
            }
            _ => { i += 1; } // skip unknown chars
        }
    }
    toks.push(Tok::Eof);
    toks
}

// ── Parser ────────────────────────────────────────────────────────────────────

struct Parser {
    toks:    Vec<Tok>,
    pos:     usize,
    var_map: HashMap<String, VarId>, // per-rule variable name → VarId
    next_vid: VarId,
}

impl Parser {
    fn new(toks: Vec<Tok>) -> Self {
        Parser { toks, pos: 0, var_map: HashMap::new(), next_vid: 0 }
    }

    fn peek(&self) -> &Tok { &self.toks[self.pos] }

    fn eat(&mut self) -> Tok {
        let t = self.toks[self.pos].clone();
        if self.pos + 1 < self.toks.len() { self.pos += 1; }
        t
    }

    fn expect_ident(&mut self) -> Option<String> {
        match self.eat() {
            Tok::Ident(s) => Some(s),
            _ => None,
        }
    }

    fn var_id(&mut self, name: &str) -> VarId {
        if let Some(&id) = self.var_map.get(name) { return id; }
        let id = self.next_vid;
        self.next_vid += 1;
        self.var_map.insert(name.to_string(), id);
        id
    }

    fn reset_vars(&mut self) {
        self.var_map.clear();
        self.next_vid = 0;
    }

    // ── Term parsing ──────────────────────────────────────────────────────────

    fn parse_term(&mut self) -> Option<Term> {
        match self.peek().clone() {
            Tok::Var(name) => {
                self.eat();
                let id = self.var_id(&name);
                Some(Term::Var(id))
            }
            Tok::Int(n) => { self.eat(); Some(Term::Int(n)) }
            Tok::Float(f) => { self.eat(); Some(Term::Float(f)) }
            Tok::Ident(name) => {
                self.eat();
                if self.peek() == &Tok::LParen {
                    self.eat(); // '('
                    let args = self.parse_term_list()?;
                    if self.peek() == &Tok::RParen { self.eat(); }
                    Some(Term::Compound(Arc::from(name.as_str()), args))
                } else {
                    Some(Term::Atom(Arc::from(name.as_str())))
                }
            }
            _ => None,
        }
    }

    fn parse_term_list(&mut self) -> Option<Vec<Term>> {
        let mut terms = Vec::new();
        loop {
            match self.parse_term() {
                Some(t) => terms.push(t),
                None    => break,
            }
            if self.peek() == &Tok::Comma { self.eat(); } else { break; }
        }
        Some(terms)
    }

    // ── Constraint parsing ────────────────────────────────────────────────────

    fn parse_constraint_as_head(&mut self) -> Option<HeadPattern> {
        let name = match self.peek().clone() {
            Tok::Ident(s) => { self.eat(); s }
            _ => return None,
        };
        let args = if self.peek() == &Tok::LParen {
            self.eat();
            let a = self.parse_term_list().unwrap_or_default();
            if self.peek() == &Tok::RParen { self.eat(); }
            a
        } else { vec![] };
        let arity = args.len();
        Some(HeadPattern { functor: Arc::from(name.as_str()), arity, args })
    }

    fn parse_head_list(&mut self) -> Option<Vec<HeadPattern>> {
        let mut heads = Vec::new();
        loop {
            match self.parse_constraint_as_head() {
                Some(h) => heads.push(h),
                None    => break,
            }
            // Peek ahead: comma followed by a non-rule-op token = more heads
            if self.peek() == &Tok::Comma {
                // Save position
                let saved = self.pos;
                self.eat(); // consume comma
                match self.peek() {
                    Tok::Ident(_) => { /* continue */ }
                    _ => { self.pos = saved; break; }
                }
            } else { break; }
        }
        Some(heads)
    }

    fn parse_body_item(&mut self) -> Option<BodyItem> {
        match self.peek().clone() {
            Tok::Ident(ref s) if s == "true" => { self.eat(); Some(BodyItem::True) }
            Tok::Ident(name) => {
                self.eat();
                let args = if self.peek() == &Tok::LParen {
                    self.eat();
                    let a = self.parse_term_list().unwrap_or_default();
                    if self.peek() == &Tok::RParen { self.eat(); }
                    a
                } else { vec![] };
                Some(BodyItem::Constraint(Arc::from(name.as_str()), args))
            }
            _ => None,
        }
    }

    fn parse_body(&mut self) -> Vec<BodyItem> {
        let mut body = Vec::new();
        loop {
            match self.parse_body_item() {
                Some(bi) => body.push(bi),
                None     => break,
            }
            if self.peek() == &Tok::Comma { self.eat(); } else { break; }
        }
        if body.is_empty() { body.push(BodyItem::True); }
        body
    }

    // ── Rule parsing ──────────────────────────────────────────────────────────

    fn parse_rule(&mut self, rule_idx: usize) -> Option<CHRRule> {
        self.reset_vars();

        if self.peek() == &Tok::Eof { return None; }

        // Optional  name @ 
        let name = if let Tok::Ident(s) = self.peek().clone() {
            let saved = self.pos;
            self.eat();
            if self.peek() == &Tok::At {
                self.eat();
                Some(s)
            } else {
                self.pos = saved;
                None
            }
        } else { None };

        // Parse head(s).  We first parse a list, then check for '\'.
        let first_heads = self.parse_head_list()?;

        let (kept_heads, removed_heads, kind) = if self.peek() == &Tok::Backslash {
            // simpagation:  kept \ removed <=>
            self.eat();
            let removed = self.parse_head_list().unwrap_or_default();
            (first_heads, removed, RuleKind::Simpagation)
        } else {
            match self.peek() {
                Tok::ArrowSimp => {
                    self.eat();
                    (vec![], first_heads, RuleKind::Simplification)
                }
                Tok::ArrowProp => {
                    self.eat();
                    (first_heads, vec![], RuleKind::Propagation)
                }
                _ => return None,
            }
        };

        // If simpagation, consume the arrow (already consumed above for other two)
        if kind == RuleKind::Simpagation {
            match self.peek() {
                Tok::ArrowSimp => { self.eat(); }
                _ => return None,
            }
        }

        // Optional guard  |  body
        // We need to look ahead to decide if there's a guard.
        // Strategy: parse body first.  If we hit a Pipe, what came before is the guard.
        // Simpler: peek for Pipe after parsing body items.
        // For V1 (unification-only guards), the guard is expressed as a constraint in
        // the body prefixed with | .  We parse body then check.
        let body_and_guard = self.parse_body_with_optional_guard();
        let (guard, body) = body_and_guard;

        // Consume trailing '.'
        if self.peek() == &Tok::Dot { self.eat(); }

        Some(CHRRule {
            name,
            id: rule_idx,
            kind,
            kept_heads,
            removed_heads,
            guard,
            body,
        })
    }

    /// Parse  [guard '|'] body
    /// Guard in V1 = list of unify constraints; we represent as Guard::True for now
    /// since unification is handled in head matching.  A pipe-separated prefix is
    /// parsed but stored as Guard::True (future: arithmetic).
    fn parse_body_with_optional_guard(&mut self) -> (Guard, Vec<BodyItem>) {
        let body = self.parse_body();
        // Check if there's a guard separator
        if self.peek() == &Tok::Pipe {
            // What we parsed was the guard; parse the real body
            self.eat();
            let real_body = self.parse_body();
            // Guard items become Guard::True for now (V1 scope: unification only)
            (Guard::True, real_body)
        } else {
            (Guard::True, body)
        }
    }
}

// ── Public API ────────────────────────────────────────────────────────────────

#[derive(Debug)]
pub struct ParseError(pub String);

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "CHR parse error: {}", self.0)
    }
}

/// Parse a multi-rule CHR program string into a `Vec<CHRRule>`.
pub fn parse_rules(src: &str) -> Result<Vec<CHRRule>, ParseError> {
    let toks = tokenize(src);
    let mut parser = Parser::new(toks);
    let mut rules = Vec::new();
    loop {
        if parser.peek() == &Tok::Eof { break; }
        match parser.parse_rule(rules.len()) {
            Some(r) => rules.push(r),
            None    => break,
        }
    }
    Ok(rules)
}

/// Parse a single constraint string into a functor Symbol and a Vec of Term arguments.
pub fn parse_single_constraint(src: &str) -> Result<(Symbol, Vec<Term>), ParseError> {
    let toks = tokenize(src);
    let mut parser = Parser::new(toks);
    match parser.parse_constraint_as_head() {
        Some(head) => Ok((head.functor, head.args)),
        None => Err(ParseError(format!("Failed to parse constraint: {}", src))),
    }
}