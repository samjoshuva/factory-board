fn main() {
    let args: Vec<String> = std::env::args().collect();
    // Started any other way there is nothing to judge: exit 2, so it can never count as an allow.
    let code = factory_board_gate_hook::maybe_run_as_hook(&args).unwrap_or_else(|| {
        eprintln!("usage: factory-gate-hook {} <policy.json>", factory_board_gate_hook::HOOK_FLAG);
        2
    });
    std::process::exit(code);
}
