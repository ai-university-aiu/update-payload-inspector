// Import the path type - Purpose: Locate the cases
use std::path::Path;
// Import the command line - Purpose: Run each case as a user would
use update_payload_inspector::command_line::command_line_run;

// Define a function called run with words - Purpose: Run one command and collect its output
fn run(words: &[&str]) -> (i32, Vec<u8>) {
    // Prepare the output - Purpose: Capture it
    let (mut output, mut errors) = (Vec::new(), Vec::new());
    // Run the command - Purpose: Whole program path
    let code = command_line_run(std::iter::once("update_payload_inspector").chain(words.iter().copied()).map(Into::into).collect(), &mut output, &mut errors);
    // Return code and output - Purpose: Compared below
    (code, output)
}

// Define a function called validator with a file name - Purpose: Load a published schema
fn validator(name: &str) -> jsonschema::Validator {
    // Read and compile it - Purpose: A broken schema fails the test
    jsonschema::validator_for(&serde_json::from_slice(&std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("schemas").join(name)).unwrap()).unwrap()).unwrap()
}

// Apply the test attribute - Purpose: Cargo runs it
#[test]
// Define the test - Purpose: Every case gives the exact expected bytes and code, and matches the published schemas
fn every_conformance_case_matches_exactly() {
    // Find the folder - Purpose: Cases live beside the schema
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("conformance");
    // Name the schema - Purpose: Shared by all cases
    let schema = root.join("tensor_schema.json").to_string_lossy().into_owned();
    // Check the schema file against its own published schema - Purpose: They must agree
    assert!(validator("tensor_schema.schema.json").is_valid(&serde_json::from_slice(&std::fs::read(&schema).unwrap()).unwrap()));
    // Load the report schemas - Purpose: Used for every case
    let (check, describe) = (validator("check_report.schema.json"), validator("describe_report.schema.json"));
    // Prepare the count - Purpose: Guard against an empty folder
    let mut cases = 0;
    // Loop block: for each case - Purpose: Byte exact comparison
    for entry in std::fs::read_dir(root.join("cases")).unwrap() {
        // Name the folder - Purpose: Inputs and expectations
        let folder = entry.unwrap().path();
        // Run the check - Purpose: JSON report
        let (code, output) = run(&["check", "--schema", &schema, "--messages", folder.join("captures").to_str().unwrap(), "--format", "json"]);
        // Compare the bytes - Purpose: Exact report
        assert_eq!(String::from_utf8_lossy(&output), std::fs::read_to_string(folder.join("expected_report.json")).unwrap(), "{folder:?}");
        // Compare the code - Purpose: Exact exit code
        assert_eq!(code.to_string(), std::fs::read_to_string(folder.join("expected_exit_code.txt")).unwrap().trim(), "{folder:?}");
        // Validate the report - Purpose: Published contract
        assert!(check.is_valid(&serde_json::from_slice(&output).unwrap()), "{folder:?}");
        // Loop block: describe every readable message - Purpose: Second contract
        for message in std::fs::read_dir(folder.join("captures")).unwrap() {
            // Describe it - Purpose: With the descriptor
            let (code, output) = run(&["describe", "--message", message.unwrap().path().to_str().unwrap(), "--schema", &schema, "--format", "json"]);
            // Validate when readable - Purpose: Published contract
            if code == 0 { assert!(describe.is_valid(&serde_json::from_slice(&output).unwrap()), "{folder:?}"); }
        }
        // Count the case - Purpose: Guard
        cases += 1;
    }
    // All shipped cases ran - Purpose: None silently lost
    assert_eq!(cases, 14);
}
