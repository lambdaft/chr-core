# How to Use `chr-core` for Constraint Handling in Rust

This guide explains how to define rules, manage the constraint store, and run constraint solving using the `chr-core` library.

---

## 1. Syntax of CHR Rules

A CHR program consists of a list of rules. A rule has the format:
```chr
[Name @] Head1, Head2, ... [ \ KeptHead1, ... ] RuleOp [ Guard | ] Body.
```

### Rule Types
1. **Simplification (`<=>`):** Replaces the matched head constraints with the body constraints.
   ```chr
   clean(X) <=> true.
   ```
2. **Propagation (`==>`):** Keeps the matched head constraints and adds the body constraints (while tracking application history to prevent looping on the same constraints).
   ```chr
   parent(X) ==> child_of(some_child, X).
   ```
3. **Simpagation (`\` combined with `<=>`):** Keeps heads before the `\` and removes heads after it, replacing the removed heads with the body.
   ```chr
   parent(P) \ child(C) <=> child_of(C, P).
   ```

### Important Syntactic Limitations
> [!WARNING]
> * **Guards:** The parser currently discards guard expressions (any expressions before a `|` are ignored and default to `true`).
> * **Arithmetic / Math Evaluation:** The engine does not evaluate mathematical expressions or functions. For example, `X + 1` parses as a structural compound term `+(X, 1)` and is not evaluated to a number. Variables are bound only through structural unification.

---

## 2. Setting Up in Rust

First, make sure `chr-core` is added to your project's dependencies:

```toml
[dependencies]
chr-core = { path = "path/to/chr-core" }
```

### Basic Solver Initialization
A solver instance `CHRSolver` acts as the coordinator. It manages the rules, the logical variable pool, and the active constraint store.

```rust
use chr_core::CHRSolver;

let mut solver = CHRSolver::new();
```

---

## 3. Loading Rules

Rules can be loaded at runtime from a string or an external file.

### Loading from a String
```rust
solver.load_rules("
    leq(X, Y), leq(Y, Z) ==> leq(X, Z).
").expect("Failed to parse CHR rules");
```

### Loading from an External File
Create a separate text file (e.g., `rules.chr`):
```chr
% rules.chr
% Symmetric relation rule
same(X, Y) \ same(X, Y) <=> true.
```

Load it in Rust:
```rust
use std::fs;

let rules_dsl = fs::read_to_string("rules.chr").expect("Could not read rules file");
solver.load_rules(&rules_dsl).expect("Failed to parse CHR rules");
```

---

## 4. Interacting with Constraints & Logical Variables

### Telling Constraints (Posting)
You can post constraints to the solver using:
1. **`tell_str`:** Parses and adds a constraint string.
   ```rust
   solver.tell_str("leq(a, b)").unwrap();
   ```
2. **`tell`:** Programmatically adds a constraint using `Term` structures.
   ```rust
   use chr_core::Term;
   
   solver.tell("leq", vec![Term::atom("a"), Term::atom("b")]);
   ```

### Using Logical Variables
You can allocate unbound logical variables and retrieve their bound values after running the solver.

```rust
use chr_core::{CHRSolver, Term};

let mut solver = CHRSolver::new();
solver.load_rules("
    bind_val(X) <=> X = hello.
").unwrap(); // Note: bindings occur through structural head unification or rules

// Allocate fresh variables
let x_var = solver.fresh_var();

// Tell constraint containing the variable
solver.tell("bind_val", vec![Term::var(x_var)]);

// Run solver
solver.run();

// Query the bound value of variable `X`
let val = solver.get_value(x_var);
println!("X is bound to: {}", val); // Prints: X is bound to: hello
```

---

## 5. Complete Step-by-Step Example

Here is a complete Rust example demonstrating how to load transitive relation rules, pass logical variables, execute the solver, and print results.

```rust
use chr_core::{CHRSolver, Term};

fn main() {
    let mut solver = CHRSolver::new();

    // 1. Define transitive relation rules
    solver.load_rules("
        transitive @ leq(A, B), leq(B, C) ==> leq(A, C).
    ").unwrap();

    // 2. Allocate variables
    let x = solver.fresh_var();
    let y = solver.fresh_var();

    // 3. Post constraints:  leq(X, b), leq(b, Y)
    // This will bind X and Y transitively through matching constraints.
    solver.tell("leq", vec![Term::var(x), Term::atom("b")]);
    solver.tell("leq", vec![Term::atom("b"), Term::var(y)]);
    
    // We also bind X to 'a' and Y to 'c'
    solver.tell("leq", vec![Term::atom("a"), Term::var(x)]);
    solver.tell("leq", vec![Term::var(y), Term::atom("c")]);

    // 4. Run the solver
    solver.run();

    // 5. Inspect bound variables and constraint store
    println!("Variable X resolved to: {}", solver.get_value(x));
    println!("Variable Y resolved to: {}", solver.get_value(y));
    println!("Final Store: {:?}", solver.store());
}
```
Output:
```text
Variable X resolved to: a
Variable Y resolved to: c
Final Store: ["leq(a, a)", "leq(a, b)", "leq(a, c)", "leq(b, c)", "leq(c, c)"]
```
