// Define a function called main - Purpose: Hand the arguments to the library and exit with its code
fn main() {
    // Run the command - Purpose: All logic lives in the library so tests can reach it
    let code = update_payload_inspector::command_line::command_line_run(std::env::args_os().collect(), &mut std::io::stdout(), &mut std::io::stderr());
    // Exit with the code - Purpose: Scripts read the verdict from it
    std::process::exit(code);
}
