// Declare the failure module - Purpose: Failure kinds and exit codes
pub mod error_model;
// Declare the strict JSON module - Purpose: Refuse repeated keys
pub mod strict_json;
// Declare the schema module - Purpose: Load and validate the declared schema
pub mod schema_file;
// Declare the message module - Purpose: The common record and reader choice
pub mod tensor_message;
// Declare the safetensors module - Purpose: First container
pub mod safetensors_reader;
// Declare the array module - Purpose: One NumPy array
pub mod npy_reader;
// Declare the archive module - Purpose: Zip with byte accounting
pub mod zip_reader;
// Declare the npz module - Purpose: Second container
pub mod npz_reader;
// Declare the protobuf module - Purpose: Third container
pub mod protobuf_reader;
// Declare the checker module - Purpose: The rules
pub mod checker;
// Declare the report module - Purpose: JSON and text
pub mod report;
// Declare the storage module - Purpose: Local files and the door to cloud adapters
pub mod storage;
// Build the cloud module only with its feature - Purpose: The default build has no network code
#[cfg(feature = "cloud_storage")]
// Declare the cloud module - Purpose: Object storage adapters
pub mod cloud_storage;
// Declare the command line module - Purpose: The command words
pub mod command_line;
