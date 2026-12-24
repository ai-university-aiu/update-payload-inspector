// Import the shared builders - Purpose: Real message bytes
mod common;
// Import the builders - Purpose: Shorter names
use common::*;
// Import interior mutability - Purpose: The pretend storage records calls
use std::cell::RefCell;
// Import the checker - Purpose: The unit under test
use update_payload_inspector::checker::checker_run_check;
// Import the failures - Purpose: The pretend storage raises them
use update_payload_inspector::error_model::ToolError;
// Import the schema - Purpose: The shared schema
use update_payload_inspector::schema_file::schema_file_parse;
// Import the storage door - Purpose: What the pretend storage implements
use update_payload_inspector::storage::{Listed, Storage};

// Define a record called Pretend - Purpose: A storage that answers from memory and records every call
struct Pretend { files: Vec<(&'static str, u64, Vec<u8>)>, calls: RefCell<Vec<String>> }

// Implement the storage door - Purpose: The checker cannot tell the difference
impl Storage for Pretend {
    // Define listing - Purpose: Answer in the order given, which the checker must sort
    fn storage_list(&self, _location: &str) -> Result<Vec<Listed>, ToolError> { Ok(self.files.iter().map(|file| Listed { name: file.0.into(), location: file.0.into() }).collect()) }
    // Define sizing - Purpose: Record the question
    fn storage_size(&self, location: &str) -> Result<u64, ToolError> { self.calls.borrow_mut().push(format!("size {location}")); Ok(self.files.iter().find(|file| file.0 == location).unwrap().1) }
    // Define reading - Purpose: Record the read and its limit
    fn storage_read(&self, location: &str, limit: u64) -> Result<Vec<u8>, ToolError> { self.calls.borrow_mut().push(format!("read {location} {limit}")); Ok(self.files.iter().find(|file| file.0 == location).unwrap().2.clone()) }
    // Define writing - Purpose: The checker must never write
    fn storage_write(&self, _location: &str, _bytes: &[u8]) -> Result<(), ToolError> { panic!("the checker must not write") }
}

// Apply the test attribute - Purpose: Cargo runs it
#[test]
// Define the test - Purpose: An oversized capture is never read
fn oversized_capture_is_never_read() {
    // Build the storage - Purpose: One file claiming a huge size
    let storage = Pretend { files: vec![("big.safetensors", 1 << 40, vec![])], calls: RefCell::default() };
    // Run the check - Purpose: The unit under test
    let report = checker_run_check(&storage, &schema_file_parse(SCHEMA.as_bytes()).ok().unwrap(), "anywhere").ok().unwrap();
    // Only the size was asked - Purpose: No read happened
    assert_eq!(*storage.calls.borrow(), ["size big.safetensors"]);
    // The violation is reported - Purpose: It is a finding
    assert_eq!(report.violations[0].rule, "message_too_large");
}

// Apply the test attribute - Purpose: Cargo runs it
#[test]
// Define the test - Purpose: Messages are judged in name order with the schema limit
fn messages_are_judged_in_name_order() {
    // Build two files - Purpose: Listed out of order
    let storage = Pretend { files: vec![("b.safetensors", 10, clean_safetensors()), ("a.safetensors", 10, clean_safetensors())], calls: RefCell::default() };
    // Run the check - Purpose: The unit under test
    let report = checker_run_check(&storage, &schema_file_parse(SCHEMA.as_bytes()).ok().unwrap(), "anywhere").ok().unwrap();
    // Order and limit are as specified - Purpose: Deterministic and bounded
    assert_eq!(*storage.calls.borrow(), ["size a.safetensors", "read a.safetensors 4096", "size b.safetensors", "read b.safetensors 4096"]);
    // Both were checked - Purpose: Count
    assert_eq!(report.messages_checked, 2);
}

// Apply the test attribute - Purpose: Cargo runs it
#[test]
// Define the test - Purpose: Nothing checked is not a pass
fn empty_location_is_not_a_pass() {
    // Build an empty storage - Purpose: No files
    let storage = Pretend { files: vec![], calls: RefCell::default() };
    // The check fails as unreadable - Purpose: Exit code three
    assert!(matches!(checker_run_check(&storage, &schema_file_parse(SCHEMA.as_bytes()).ok().unwrap(), "anywhere"), Err(ToolError::Unreadable(_))));
}
