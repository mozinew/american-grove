fn main() {
    if std::env::args().any(|argument| argument == "--mcp-stdio") {
        if let Err(error) = american_grove_lib::run_stdio() {
            // stdout belongs to the MCP transport; diagnostics go to stderr only.
            eprintln!("[american-grove-mcp] {error}");
            std::process::exit(1);
        }
    } else {
        american_grove_lib::run();
    }
}
