// Prevents an extra console window on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // Started as the gate hook by the agent's settings: decide one tool call and exit.
    let args: Vec<String> = std::env::args().collect();
    if let Some(code) = factory_board_lib::gate_hook::maybe_run_as_hook(&args) {
        std::process::exit(code);
    }
    // Or as the board's tool server, forwarding an agent's calls to the running app.
    if let Some(code) = factory_board_lib::board_mcp::maybe_run_as_server(&args) {
        std::process::exit(code);
    }
    factory_board_lib::run()
}
