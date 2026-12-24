// Import the property testing tools - Purpose: Random inputs
use proptest::prelude::*;
// Import the reader - Purpose: The hostile input door
use update_payload_inspector::tensor_message::tensor_message_read;
// Import the schema parser - Purpose: The other input door
use update_payload_inspector::schema_file::schema_file_parse;
// Import the shared builders - Purpose: Real bytes to damage
mod common;

// Define the properties - Purpose: No input makes the tool panic
proptest! {
    // Apply the attribute - Purpose: Cargo runs it
    #[test]
    // Random bytes never crash any reader - Purpose: Hostile captures
    fn random_bytes_never_crash(bytes in proptest::collection::vec(any::<u8>(), 0..400), kind in 0usize..3) {
        // Load the descriptor - Purpose: Protobuf needs it
        let schema = schema_file_parse(common::SCHEMA.as_bytes()).ok().unwrap();
        // Read under each name - Purpose: Only absence of panic matters
        let _ = tensor_message_read(["a.safetensors", "a.npz", "a.pb"][kind], &bytes, schema.protobuf_descriptor.as_ref(), 4096);
    }

    // Apply the attribute - Purpose: Cargo runs it
    #[test]
    // Damaged real archives never crash - Purpose: Reach deeper code than random bytes
    fn damaged_archives_never_crash(position in 0usize..400, value in any::<u8>()) {
        // Build a real archive - Purpose: Then damage one byte
        let mut bytes = common::zip_bytes(&[("layer.weight.npy", &common::npy_bytes("'<f4'", "(2, 2)", &[0; 16]))], position % 2 == 0);
        // Damage it - Purpose: One byte
        let index = position % bytes.len();
        // Set the byte - Purpose: The damage
        bytes[index] = value;
        // Read it - Purpose: No panic
        let _ = tensor_message_read("a.npz", &bytes, None, 4096);
    }

    // Apply the attribute - Purpose: Cargo runs it
    #[test]
    // Appended bytes never pass silently - Purpose: The promise of byte accounting
    fn appended_bytes_never_pass(tail in proptest::collection::vec(any::<u8>(), 1..50)) {
        // Append to a clean message - Purpose: Smuggling attempt
        let bytes = [common::clean_safetensors(), tail].concat();
        // Read it - Purpose: Either unreadable or flagged
        let flagged = tensor_message_read("a.safetensors", &bytes, None, 4096).map(|message| !message.extra_items.is_empty()).unwrap_or(true);
        // Never clean - Purpose: The property
        prop_assert!(flagged);
    }

    // Apply the attribute - Purpose: Cargo runs it
    #[test]
    // Random schema bytes never crash - Purpose: Hostile schemas
    fn random_schema_never_crashes(text in "\\PC{0,200}") {
        // Parse it - Purpose: No panic
        let _ = schema_file_parse(text.as_bytes());
    }
}
