// Import the shared builders - Purpose: Real message bytes
mod common;
// Import the builders - Purpose: Shorter names
use common::*;

// Define a function called run_one with a label, a file name and bytes - Purpose: Check one message through the real program path
fn run_one(label: &str, name: &str, bytes: &[u8]) -> (i32, serde_json::Value) {
    // Make a folder - Purpose: The captures and the schema live apart
    let folder = temporary_folder(label);
    // Write the schema - Purpose: The shared one
    std::fs::write(folder.join("schema.json"), SCHEMA).unwrap();
    // Write the message - Purpose: The only capture
    std::fs::create_dir(folder.join("captures")).unwrap();
    // Write the bytes - Purpose: The case under test
    std::fs::write(folder.join("captures").join(name), bytes).unwrap();
    // Build the arguments - Purpose: The documented command
    let arguments = ["update_payload_inspector".into(), "check".into(), "--schema".into(), folder.join("schema.json").into_os_string(), "--messages".into(), folder.join("captures").into_os_string(), "--format".into(), "json".into()];
    // Prepare the output - Purpose: Capture it
    let (mut output, mut errors) = (Vec::new(), Vec::new());
    // Run the command - Purpose: Real readers and checker
    let code = update_payload_inspector::command_line::command_line_run(arguments.to_vec(), &mut output, &mut errors);
    // Remove the folder - Purpose: Leave nothing behind
    let _ = std::fs::remove_dir_all(folder);
    // Return code and report - Purpose: The assertions read both
    (code, serde_json::from_slice(&output).unwrap_or(serde_json::Value::Null))
}

// Define a function called rules with a report - Purpose: The rule names found
fn rules(report: &serde_json::Value) -> Vec<String> {
    // Collect the names - Purpose: Order follows the report
    report["violations"].as_array().map(|list| list.iter().map(|item| item["rule"].as_str().unwrap().to_string()).collect()).unwrap_or_default()
}

// Define a macro called case - Purpose: One test per message case
macro_rules! case {
    // Match name, file, bytes, code and rules - Purpose: Keep each case to one line
    ($test:ident, $file:expr, $bytes:expr, $code:expr, $rules:expr) => {
        // Apply the test attribute - Purpose: Cargo runs it
        #[test]
        // Define the test - Purpose: Run and compare
        fn $test() {
            // Run the message - Purpose: Whole path
            let (code, report) = run_one(stringify!($test), $file, &$bytes[..]);
            // Compare the rules - Purpose: Exactly these
            assert_eq!(rules(&report), Vec::<&str>::from($rules), "{report}");
            // Compare the code - Purpose: The documented exit code
            assert_eq!(code, $code, "{report}");
        }
    };
}

// Define a function called st with a header and a data length - Purpose: Short safetensors builder
fn st(header: &str, length: usize) -> Vec<u8> { safetensors_bytes(header, &vec![0; length]) }

// Define the constant called WEIGHT - Purpose: The declared tensor entry
const WEIGHT: &str = r#""layer.weight":{"dtype":"F32","shape":[2,2],"data_offsets":[0,16]}"#;

// A clean safetensors message passes - Purpose: The promise kept
case!(clean_safetensors_passes, "a.safetensors", clean_safetensors(), 0, []);
// A hidden table is undeclared - Purpose: The example from the problem
case!(hidden_table_is_found, "a.safetensors", st(&format!(r#"{{{WEIGHT},"user_rows":{{"dtype":"U8","shape":[8],"data_offsets":[16,24]}}}}"#), 24), 1, ["undeclared_tensor"]);
// A wrong type is found - Purpose: Type rule
case!(wrong_type_is_found, "a.safetensors", st(r#"{"layer.weight":{"dtype":"I32","shape":[2,2],"data_offsets":[0,16]}}"#, 16), 1, ["wrong_data_type"]);
// A wrong shape is found - Purpose: Shape rule
case!(wrong_shape_is_found, "a.safetensors", st(r#"{"layer.weight":{"dtype":"F32","shape":[2,3],"data_offsets":[0,24]}}"#, 24), 1, ["wrong_shape"]);
// A large tensor is found - Purpose: Byte limit rule
case!(large_tensor_is_found, "a.safetensors", st(r#"{"layer.weight":{"dtype":"F32","shape":[20,2],"data_offsets":[0,160]}}"#, 160), 1, ["tensor_too_large"]);
// A large message is found - Purpose: Total limit rule
case!(large_message_is_found, "a.safetensors", vec![0u8; 5000], 1, ["message_too_large"]);
// A missing tensor is found - Purpose: Required rule
case!(missing_tensor_is_found, "a.safetensors", st("{}", 0), 1, ["missing_tensor"]);
// Trailing bytes are found - Purpose: Hidden bytes after the last tensor
case!(trailing_bytes_are_found, "a.safetensors", st(&format!("{{{WEIGHT}}}"), 20), 1, ["non_tensor_content"]);
// Undeclared metadata is found - Purpose: Extra fields
case!(undeclared_metadata_is_found, "a.safetensors", st(&format!(r#"{{"__metadata__":{{"rows":"alice"}},{WEIGHT}}}"#), 16), 1, ["non_tensor_content"]);
// Allowed metadata within its limit passes - Purpose: Declared extras
case!(allowed_metadata_passes, "a.safetensors", st(&format!(r#"{{"__metadata__":{{"format":"pt"}},{WEIGHT}}}"#), 16), 0, []);
// Allowed metadata over its limit is found - Purpose: A declared key is not a free pipe
case!(long_metadata_is_found, "a.safetensors", st(&format!(r#"{{"__metadata__":{{"format":"ptpt"}},{WEIGHT}}}"#), 16), 1, ["non_tensor_content"]);
// An unknown header key is found - Purpose: Extra fields inside an entry
case!(unknown_entry_key_is_found, "a.safetensors", st(r#"{"layer.weight":{"dtype":"F32","shape":[2,2],"data_offsets":[0,16],"note":"x"}}"#, 16), 1, ["non_tensor_content"]);
// Padding whitespace inside the header is found - Purpose: Whitespace can carry data
case!(header_whitespace_is_found, "a.safetensors", st(&format!("{{  \n\t{WEIGHT}}}"), 16), 1, ["non_tensor_content"]);
// Long space padding is found - Purpose: Only alignment padding is normal
case!(long_header_padding_is_found, "a.safetensors", st(&format!("{{{WEIGHT}}}            "), 16), 1, ["non_tensor_content"]);
// A huge claimed header is unreadable - Purpose: Hostile size refused before reading
case!(huge_header_is_unreadable, "a.safetensors", u64::MAX.to_le_bytes(), 3, []);
// A huge claimed shape is unreadable - Purpose: Arithmetic overflow refused
case!(huge_shape_is_unreadable, "a.safetensors", st(r#"{"layer.weight":{"dtype":"F32","shape":[18446744073709551615,2],"data_offsets":[0,16]}}"#, 16), 3, []);
// A repeated name is unreadable - Purpose: One name must not hide another
case!(repeated_name_is_unreadable, "a.safetensors", st(&format!("{{{WEIGHT},{WEIGHT}}}"), 16), 3, []);
// An unsupported kind is found - Purpose: Fail closed
case!(unsupported_file_is_found, "a.pt", b"hello", 1, ["non_tensor_content", "missing_tensor"]);
// A clean npz passes - Purpose: The second container
case!(clean_npz_passes, "a.npz", zip_bytes(&[("layer.weight.npy", &npy_bytes("'<f4'", "(2, 2)", &[0; 16]))], false), 0, []);
// A compressed npz passes - Purpose: Deflate support
case!(compressed_npz_passes, "a.npz", zip_bytes(&[("layer.weight.npy", &npy_bytes("'<f4'", "(2, 2)", &[0; 16]))], true), 0, []);
// A table of records is non tensor content - Purpose: Rows of user data
case!(record_array_is_found, "a.npz", zip_bytes(&[("layer.weight.npy", &npy_bytes("[('name', '<U5'), ('age', '<i4')]", "(1,)", &[0; 24]))], false), 1, ["non_tensor_content", "missing_tensor"]);
// An extra archive member is found - Purpose: Non array files
case!(extra_member_is_found, "a.npz", zip_bytes(&[("layer.weight.npy", &npy_bytes("'<f4'", "(2, 2)", &[0; 16])), ("rows.csv", b"a,b")], false), 1, ["non_tensor_content"]);
// Surplus npy bytes are found - Purpose: Hidden bytes inside a member
case!(npy_surplus_is_found, "a.npz", zip_bytes(&[("layer.weight.npy", &npy_bytes("'<f4'", "(2, 2)", &[0; 20]))], false), 1, ["non_tensor_content"]);
// Bytes before the archive are found or refused - Purpose: A prefix must not pass
case!(prefixed_archive_is_unreadable, "a.npz", [b"SECRET".to_vec(), zip_bytes(&[("layer.weight.npy", &npy_bytes("'<f4'", "(2, 2)", &[0; 16]))], false)].concat(), 3, []);
// A truncated archive is unreadable - Purpose: Corrupt container
case!(broken_npz_is_unreadable, "a.npz", b"PK\x03\x04broken", 3, []);
// A decompression bomb is refused - Purpose: Unpacked size is limited before unpacking
case!(bomb_is_too_large, "a.npz", zip_bytes(&[("layer.weight.npy", &vec![0u8; 100_000])], true), 1, ["message_too_large"]);

// Define a function called tensor_record with name, type, shape bytes and data - Purpose: One protobuf tensor
fn tensor_record(name: &str, kind: &str, shape: &[u8], data: &[u8]) -> Vec<u8> {
    // Join the fields - Purpose: Numbers follow the schema descriptor
    [field_bytes(1, name.as_bytes()), field_bytes(2, kind.as_bytes()), field_bytes(3, shape), field_bytes(4, data)].concat()
}

// A clean protobuf message passes - Purpose: The third container
case!(clean_protobuf_passes, "a.pb", [field_bytes(1, &tensor_record("layer.weight", "float32", &[2, 2], &[0; 16])), field_number(2, 7)].concat(), 0, []);
// An unknown message field is found - Purpose: Extra fields
case!(unknown_protobuf_field_is_found, "a.pb", [field_bytes(1, &tensor_record("layer.weight", "float32", &[2, 2], &[0; 16])), field_bytes(9, b"alice")].concat(), 1, ["non_tensor_content"]);
// A repeated single field is found - Purpose: The last value must not hide the first
case!(repeated_protobuf_field_is_found, "a.pb", field_bytes(1, &[tensor_record("layer.weight", "float32", &[2, 2], &[0; 16]), field_bytes(1, b"layer.weight")].concat()), 1, ["non_tensor_content"]);
// A repeated tensor name is found - Purpose: Two tensors under one name
case!(repeated_protobuf_tensor_is_found, "a.pb", field_bytes(1, &tensor_record("layer.weight", "float32", &[2, 2], &[0; 16])).repeat(2), 1, ["non_tensor_content"]);
// Data longer than the shape is found - Purpose: Length arithmetic
case!(long_protobuf_data_is_found, "a.pb", field_bytes(1, &tensor_record("layer.weight", "float32", &[2, 2], &[0; 20])), 1, ["non_tensor_content"]);
// A padded number is found - Purpose: Longer encodings can carry data
case!(padded_varint_is_found, "a.pb", [field_bytes(1, &tensor_record("layer.weight", "float32", &[2, 2], &[0; 16])), vec![16, 0x87, 0x00]].concat(), 1, ["non_tensor_content"]);
// A truncated protobuf is unreadable - Purpose: Corrupt container
case!(broken_protobuf_is_unreadable, "a.pb", [10u8, 100, 1], 3, []);
// An npy encoded protobuf passes only when it matches - Purpose: Inner and outer must agree
#[test]
// Define the test - Purpose: Flower style arrays
fn npy_encoded_protobuf_is_checked() {
    // Switch the encoding - Purpose: Same schema with npy data
    let schema = update_payload_inspector::schema_file::schema_file_parse(SCHEMA.replace("\"raw\"", "\"npy\"").as_bytes()).ok().unwrap();
    // Build a matching and a lying message - Purpose: Both cases
    let good = field_bytes(1, &tensor_record("layer.weight", "float32", &[2, 2], &npy_bytes("'<f4'", "(2, 2)", &[0; 16])));
    // Build the lying one - Purpose: Inner shape differs
    let lying = field_bytes(1, &tensor_record("layer.weight", "float32", &[2, 2], &npy_bytes("'<f4'", "(4, 2)", &[0; 32])));
    // Read both - Purpose: Through the real reader
    let read = |bytes: &[u8]| update_payload_inspector::tensor_message::tensor_message_read("a.pb", bytes, schema.protobuf_descriptor.as_ref(), 4096).unwrap();
    // The good one has no extras - Purpose: Pass
    assert!(read(&good).extra_items.is_empty());
    // The lying one has one - Purpose: Found
    assert_eq!(read(&lying).extra_items.len(), 1);
}
// A declared extra field sent twice is found - Purpose: A small allowance must not repeat into a large one
case!(repeated_allowed_field_is_found, "a.pb", [field_bytes(1, &tensor_record("layer.weight", "float32", &[2, 2], &[0; 16])), field_number(2, 7), field_number(2, 8)].concat(), 1, ["non_tensor_content"]);
// A declared tensor extra sent twice is found - Purpose: Same rule inside a tensor
case!(repeated_allowed_tensor_field_is_found, "a.pb", field_bytes(1, &[tensor_record("layer.weight", "float32", &[2, 2], &[0; 16]), field_bytes(5, b"a"), field_bytes(5, b"b")].concat()), 1, ["non_tensor_content"]);
// A different checksum in the local header is unreadable - Purpose: Four unchecked bytes could carry data
case!(changed_local_checksum_is_unreadable, "a.npz", { let mut bytes = zip_bytes(&[("layer.weight.npy", &npy_bytes("'<f4'", "(2, 2)", &[0; 16]))], false); bytes[14] ^= 1; bytes }, 3, []);
// An archive comment is found - Purpose: Bytes after the end record
case!(archive_comment_is_found, "a.npz", [zip_bytes(&[("layer.weight.npy", &npy_bytes("'<f4'", "(2, 2)", &[0; 16]))], false), b"rows".to_vec()].concat(), 1, ["non_tensor_content"]);
// A gap between members and the directory is found - Purpose: Bytes no record explains
case!(archive_gap_is_found, "a.npz", { let mut bytes = zip_bytes(&[("layer.weight.npy", &npy_bytes("'<f4'", "(2, 2)", &[0; 16]))], false); let end = bytes.len() - 22; let start = u32::from_le_bytes(bytes[end + 16..end + 20].try_into().unwrap()); bytes.splice(start as usize..start as usize, *b"rows"); let end = bytes.len() - 22; bytes[end + 16..end + 20].copy_from_slice(&(start + 4).to_le_bytes()); bytes }, 1, ["non_tensor_content"]);
