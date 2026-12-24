// Build these tests only with the cloud feature - Purpose: The default build has no cloud code
#![cfg(feature = "cloud_storage")]
// Import the shared builders - Purpose: Real message bytes
mod common;
// Import the builders - Purpose: Shorter names
use common::*;
// Import shared pointers - Purpose: One store for the whole test
use std::sync::Arc;
// Import the checker - Purpose: Run over the adapter
use update_payload_inspector::checker::checker_run_check;
// Import the adapter - Purpose: The unit under test
use update_payload_inspector::cloud_storage::CloudStorage;
// Import the schema - Purpose: Shared schema
use update_payload_inspector::schema_file::schema_file_parse;
// Import the storage door - Purpose: Call the adapter
use update_payload_inspector::storage::Storage;

// Define a function called memory_adapter - Purpose: The real adapter over a store held in memory
fn memory_adapter() -> CloudStorage {
    // Make one shared store - Purpose: Writes are seen by reads
    let store: Arc<dyn object_store::ObjectStore> = Arc::new(object_store::memory::InMemory::new());
    // Build the adapter - Purpose: The factory hands out the same store
    CloudStorage::cloud_storage_with_factory(Box::new(move |_, _, _| Ok(store.clone()))).ok().unwrap()
}

// Apply the test attribute - Purpose: Cargo runs it
#[test]
// Define the test - Purpose: Listing, judging, limits and writing for all three address forms
fn three_address_forms_behave_the_same() {
    // Loop block: for each address form - Purpose: No platform is second class
    for base in ["s3://bucket", "gs://bucket", "abfss://container@account.dfs.core.windows.net"] {
        // Build the adapter - Purpose: Fresh store
        let storage = memory_adapter();
        // Seed two messages and a neighbor - Purpose: The neighbor shares a name prefix only
        for key in ["run/a.safetensors", "run/deep/b.safetensors", "run_other/c.safetensors"] { storage.storage_write(&format!("{base}/{key}"), &clean_safetensors()).ok().unwrap(); }
        // Run the check - Purpose: Through the adapter
        let report = checker_run_check(&storage, &schema_file_parse(SCHEMA.as_bytes()).ok().unwrap(), &format!("{base}/run")).ok().unwrap();
        // Only the two under the folder - Purpose: Folder meaning
        assert_eq!((report.messages_checked, report.verdict), (2, "pass"), "{base}");
        // One object lists itself - Purpose: File form
        assert_eq!(storage.storage_list(&format!("{base}/run/a.safetensors")).ok().unwrap()[0].name, "a.safetensors");
        // The read limit holds - Purpose: Bounded
        assert!(storage.storage_read(&format!("{base}/run/a.safetensors"), 4).is_err());
        // A missing object is an error - Purpose: Never empty success
        assert!(storage.storage_size(&format!("{base}/run/none")).is_err());
        // A dotted path is refused - Purpose: No climbing
        assert!(storage.storage_list(&format!("{base}/run/../x")).is_err());
        // An empty folder is not a pass - Purpose: Nothing checked
        assert!(checker_run_check(&storage, &schema_file_parse(SCHEMA.as_bytes()).ok().unwrap(), &format!("{base}/nothing")).is_err());
    }
    // A foreign host is refused - Purpose: The account form is strict
    assert!(memory_adapter().storage_size("abfss://c@evil.example.com/x").is_err());
}
