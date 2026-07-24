use chr_core::CHRSolver;

fn main() {
    let mut solver = CHRSolver::new();
    println!("Loading rules...");
    // Let's use simple leq rules that do not require guards or body unifications
    solver.load_rules("
        leq(X, Y), leq(Y, Z) ==> leq(X, Z).
    ").unwrap();

    println!("Adding constraints...");
    solver.tell_str("leq(a, b)").unwrap();
    solver.tell_str("leq(b, c)").unwrap();

    println!("Running...");
    solver.run();

    println!("Store: {:?}", solver.store());
}

