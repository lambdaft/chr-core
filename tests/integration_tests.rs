use chr_core::CHRSolver;

#[test]
fn test_simplification() {
    let mut solver = CHRSolver::new();
    solver.load_rules("
        clean(X) <=> true.
    ").unwrap();
    solver.tell_str("clean(foo)").unwrap();
    solver.tell_str("keep(bar)").unwrap();
    solver.run();
    assert_eq!(solver.store(), vec!["keep(bar)"]);
}

#[test]
fn test_propagation_and_history() {
    let mut solver = CHRSolver::new();
    solver.load_rules("
        p(X) ==> q(X).
    ").unwrap();
    solver.tell_str("p(a)").unwrap();
    solver.run();
    let mut store = solver.store();
    store.sort();
    assert_eq!(store, vec!["p(a)", "q(a)"]);
}

#[test]
fn test_simpagation() {
    let mut solver = CHRSolver::new();
    solver.load_rules("
        parent(P) \\ child(C) <=> child_of(C, P).
    ").unwrap();
    solver.tell_str("parent(alice)").unwrap();
    solver.tell_str("child(bob)").unwrap();
    solver.run();
    let mut store = solver.store();
    store.sort();
    assert_eq!(store, vec!["child_of(bob, alice)", "parent(alice)"]);
}

#[test]
fn test_unification_and_transitivity() {
    let mut solver = CHRSolver::new();
    solver.load_rules("
        leq(X, Y), leq(Y, Z) ==> leq(X, Z).
    ").unwrap();
    solver.tell_str("leq(a, b)").unwrap();
    solver.tell_str("leq(b, c)").unwrap();
    solver.run();
    let mut store = solver.store();
    store.sort();
    assert_eq!(store, vec!["leq(a, b)", "leq(a, c)", "leq(b, c)"]);
}

#[test]
fn test_load_from_file() {
    let mut solver = CHRSolver::new();
    
    // Read the rules from the external file
    let dsl = std::fs::read_to_string("tests/rules.chr").expect("Failed to read rules.chr");
    solver.load_rules(&dsl).unwrap();
    
    // Add constraints and run
    solver.tell_str("leq(a, b)").unwrap();
    solver.tell_str("leq(b, c)").unwrap();
    solver.run();
    
    let mut store = solver.store();
    store.sort();
    assert_eq!(store, vec!["leq(a, b)", "leq(a, c)", "leq(b, c)"]);
}

