// Import the shared builders - Purpose: Real message bytes
mod common;
// Import the builders - Purpose: Shorter names
use common::*;
// Import the command line - Purpose: Run whole commands
use update_payload_inspector::command_line::command_line_run;
// Import the schema parser - Purpose: Schema refusals
use update_payload_inspector::schema_file::schema_file_parse;

// Define a function called run with words - Purpose: Run one command and collect its output
fn run(words: &[&str]) -> (i32, String) {
    // Prepare the output - Purpose: Capture it
    let (mut output, mut errors) = (Vec::new(), Vec::new());
    // Run the command - Purpose: Whole program path
    let code = command_line_run(std::iter::once("update_payload_inspector").chain(words.iter().copied()).map(Into::into).collect(), &mut output, &mut errors);
    // Return code and text - Purpose: Both streams
    (code, String::from_utf8_lossy(&[output, errors].concat()).into_owned())
}

// Apply the test attribute - Purpose: Cargo runs it
#[test]
// Define the test - Purpose: Bad schemas are refused
fn bad_schemas_are_refused() {
    // Loop block: for each bad edit of the good schema - Purpose: Each must fail
    for (from, to) in [("\"schema_version\":1", "\"schema_version\":2"), ("\"schema_version\":1", "\"schema_version\":1,\"schema_version\":1"), ("\"schema_version\":1", "\"schema_version\":1,\"surprise\":1"), ("\"F32\",\"maximum_bytes\"", "\"F99\",\"maximum_bytes\""), ("[\"*\",2]", "[\"*\",-2]"), ("layer.bias", "layer.weight"), ("\"maximum_message_bytes\":4096", "\"maximum_message_bytes\":99999999999"), ("\"data_field\":4", "\"data_field\":1"), ("\"raw\"", "\"zip\"")] {
        // The edit applies - Purpose: Guard against a typo in the test
        assert!(SCHEMA.contains(from));
        // The schema is refused - Purpose: Configuration error
        assert!(schema_file_parse(SCHEMA.replacen(from, to, 1).as_bytes()).is_err(), "{to}");
    }
    // The good schema loads - Purpose: Control
    assert!(schema_file_parse(SCHEMA.as_bytes()).is_ok());
}

// Apply the test attribute - Purpose: Cargo runs it
#[test]
// Define the test - Purpose: Exit codes, text report, describe, output file and links
fn commands_follow_the_contract() {
    // Make a folder - Purpose: Inputs
    let folder = temporary_folder("commands");
    // Name the paths - Purpose: Shorter lines
    let path = |name: &str| folder.join(name).to_string_lossy().into_owned();
    // Write the schema and one message - Purpose: Inputs
    std::fs::write(path("schema.json"), SCHEMA).unwrap();
    // Make the captures folder - Purpose: With a nested folder
    std::fs::create_dir_all(path("captures/phone")).unwrap();
    // Write the message - Purpose: Nested names are relative
    std::fs::write(path("captures/phone/a.safetensors"), clean_safetensors()).unwrap();
    // Unknown command words give two - Purpose: Configuration error
    assert_eq!(run(&["frobnicate"]).0, 2);
    // Missing schema file gives three - Purpose: Unreadable location
    assert_eq!(run(&["check", "--schema", &path("no.json"), "--messages", &path("captures")]).0, 3);
    // Run the text check with an output file - Purpose: Default format
    let (code, _) = run(&["check", "--schema", &path("schema.json"), "--messages", &path("captures"), "--output", &path("report.txt")]);
    // It passes - Purpose: Clean message
    assert_eq!(code, 0);
    // Read the report - Purpose: It states the limit and the loose rules
    let text = std::fs::read_to_string(path("report.txt")).unwrap();
    // Check the statements - Purpose: Required by the specification
    assert!(text.contains("cannot detect") && text.contains("any length") && text.contains("verdict: pass"), "{text}");
    // Describe the message - Purpose: Second command
    let (code, text) = run(&["describe", "--message", &path("captures/phone/a.safetensors")]);
    // It lists the tensor - Purpose: Name and shape
    assert!(code == 0 && text.contains("layer.weight") && text.contains("F32"), "{text}");
    // Describe over the size limit gives three - Purpose: Limit before read
    assert_eq!(run(&["describe", "--message", &path("captures/phone/a.safetensors"), "--maximum-bytes", "4"]).0, 3);
    // Protobuf without a schema gives two - Purpose: The descriptor is needed
    std::fs::write(path("m.pb"), []).unwrap();
    // Check the code - Purpose: Configuration error
    assert_eq!(run(&["describe", "--message", &path("m.pb")]).0, 2);
    // A link in the captures is unreadable - Purpose: Links are not followed
    std::os::unix::fs::symlink(path("schema.json"), path("captures/link.safetensors")).unwrap();
    // Check the code - Purpose: Unreadable
    assert_eq!(run(&["check", "--schema", &path("schema.json"), "--messages", &path("captures")]).0, 3);
    // A cloud address needs the feature or a reachable store - Purpose: Never a silent pass
    #[cfg(not(feature = "cloud_storage"))]
    // Check the code - Purpose: Unreadable in the default build
    assert_eq!(run(&["check", "--schema", &path("schema.json"), "--messages", "s3://nowhere/x"]).0, 3);
    // Remove the folder - Purpose: Leave nothing
    let _ = std::fs::remove_dir_all(folder);
}

// Apply the test attribute - Purpose: Cargo runs it
#[test]
// Define the test - Purpose: Reports never repeat payload values and repeat exactly
fn reports_never_echo_payload_and_are_stable() {
    // Make a folder - Purpose: Inputs
    let folder = temporary_folder("echo");
    // Write the schema - Purpose: Shared
    std::fs::write(folder.join("schema.json"), SCHEMA).unwrap();
    // Make the captures - Purpose: Secrets in metadata and in a bad header
    std::fs::create_dir(folder.join("captures")).unwrap();
    // Write the metadata secret - Purpose: A value that must not appear
    std::fs::write(folder.join("captures/a.safetensors"), safetensors_bytes(r#"{"__metadata__":{"rows":"SECRETVALUE"}}"#, b"")).unwrap();
    // Write the broken secret - Purpose: A parser error must not quote it
    std::fs::write(folder.join("captures/b.safetensors"), safetensors_bytes(r#"{"w":{"dtype":"SECRETVALUE","shape":[],"data_offsets":[0,0]}}"#, b"")).unwrap();
    // Name the words - Purpose: Same command twice
    let (schema, captures) = (folder.join("schema.json"), folder.join("captures"));
    // Define the call - Purpose: JSON report
    let call = || run(&["check", "--schema", schema.to_str().unwrap(), "--messages", captures.to_str().unwrap(), "--format", "json"]);
    // Run twice - Purpose: Determinism
    let (first, second) = (call(), call());
    // Same bytes - Purpose: No clock, no order change
    assert_eq!(first, second);
    // No secret and no machine path - Purpose: Privacy
    assert!(!first.1.contains("SECRETVALUE") && !first.1.contains(folder.to_str().unwrap()), "{}", first.1);
    // Unreadable wins - Purpose: Exit precedence
    assert_eq!(first.0, 3);
    // Remove the folder - Purpose: Leave nothing
    let _ = std::fs::remove_dir_all(folder);
}
