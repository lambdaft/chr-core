# chr-core

A lightweight, embeddable **Constraint Handling Rules (CHR)** interpreter engine written in pure Rust.

`chr-core` provides a runtime solver that allows you to write declarative constraint handling rules, load them dynamically (from strings or files), and execute them to fixpoint over a constraint store.

It is based on the refined CHR semantics ($\omega_r$) and utilizes a path-compressed Union-Find unification engine with back-tracking and trail rollbacks to support Prolog-like logical variables.

---

## Features

* **CHR Semantics:** Supports Simplification (`<=>`), Propagation (`==>`), and Simpagation (`\`) rules.
* **Refined Semantics ($\omega_r$):** Implements a LIFO/FIFO activation queue and first-argument indexing to process constraints in a predictable, depth-first execution order.
* **Logical Terms & Unification:** Supports Prolog-like terms (`Atom`, `Int`, `Float`, `Var`, `Compound`) with full structural unification, occurs check, and trail-based rollback.
* **Propagation History:** Records propagation rule applications to guarantee termination (preventing infinite propagation loops).
* **Flexible Input:** Load rules directly from strings or external `.chr` files at runtime.

---

## Quick Start

Add the library to your `Cargo.toml` (or reference it directly as a path dependency):

```toml
[dependencies]
chr-core = { path = "path/to/chr-core" }
```

Write and run a simple transitive solver in Rust:

```rust
use chr_core::CHRSolver;

fn main() {
    let mut solver = CHRSolver::new();

    // 1. Load rules from a CHR DSL string
    solver.load_rules("
        leq(X, Y), leq(Y, Z) ==> leq(X, Z).
    ").unwrap();

    // 2. Post initial constraints (tells)
    solver.tell_str("leq(a, b)").unwrap();
    solver.tell_str("leq(b, c)").unwrap();

    // 3. Run the engine to a fixpoint
    solver.run();

    // 4. Inspect the constraint store
    println!("Store: {:?}", solver.store());
    // Output: ["leq(a, b)", "leq(b, c)", "leq(a, c)"]
}
```

---

## Testing

You can run the test suite to verify the solver operations:

```bash
cargo test
```

For a detailed walkthrough and advanced patterns (e.g., using logical variables, loading from files), refer to **[HOWTO.md](HOWTO.md)**.
