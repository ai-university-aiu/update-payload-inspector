// Allow unused helpers - Purpose: Each test file uses only some of them
#![allow(dead_code)]
// Import the path types - Purpose: Temporary folders
use std::path::PathBuf;
// Import the writer trait - Purpose: Compress test members
use std::io::Write;

// Define a function called safetensors_bytes with a header and data - Purpose: Build a safetensors file exactly as the format lays it out
pub fn safetensors_bytes(header: &str, data: &[u8]) -> Vec<u8> {
    // Start with the header length - Purpose: Eight little endian bytes
    let mut bytes = (header.len() as u64).to_le_bytes().to_vec();
    // Add the header and the data - Purpose: Complete the file
    bytes.extend_from_slice(header.as_bytes());
    // Add the data - Purpose: Tensor bytes follow the header
    bytes.extend_from_slice(data);
    // Return the file - Purpose: Hand it to the test
    bytes
}

// Define a function called npy_bytes with a type code, a shape and data - Purpose: Build one NumPy array file of version one
pub fn npy_bytes(descr: &str, shape: &str, data: &[u8]) -> Vec<u8> {
    // Write the header text - Purpose: The same words NumPy writes
    let mut header = format!("{{'descr': {descr}, 'fortran_order': False, 'shape': {shape}, }}");
    // Loop block: pad to a multiple of sixty four - Purpose: As NumPy aligns data
    while (header.len() + 11) % 64 != 0 { header.push(' '); }
    // End the header - Purpose: The format requires a newline
    header.push('\n');
    // Start with magic and version - Purpose: Identify the file
    let mut bytes = b"\x93NUMPY\x01\x00".to_vec();
    // Add the header length - Purpose: Two little endian bytes
    bytes.extend_from_slice(&(header.len() as u16).to_le_bytes());
    // Add header and data - Purpose: Complete the array
    bytes.extend_from_slice(header.as_bytes());
    // Add the data - Purpose: Array bytes follow
    bytes.extend_from_slice(data);
    // Return the array - Purpose: Hand it to the test
    bytes
}

// Define a function called zip_bytes with members and a compression flag - Purpose: Build a plain zip archive as NumPy npz uses
pub fn zip_bytes(members: &[(&str, &[u8])], deflate: bool) -> Vec<u8> {
    // Prepare the file and directory - Purpose: Two parts of the archive
    let (mut file, mut directory) = (Vec::new(), Vec::new());
    // Loop block: for each member, write both records - Purpose: Local header then central entry
    for (name, content) in members {
        // Compress when asked - Purpose: Cover both supported methods
        let stored = if deflate { let mut encoder = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default()); encoder.write_all(content).unwrap(); encoder.finish().unwrap() } else { content.to_vec() };
        // Build the shared fields - Purpose: Method, time, checksum and sizes
        let mut shared = vec![20, 0, 0, 0, if deflate { 8 } else { 0 }, 0, 0, 0, 33, 0];
        // Add checksum and sizes - Purpose: Readers verify them
        for value in [crc32fast::hash(content), stored.len() as u32, content.len() as u32] { shared.extend_from_slice(&value.to_le_bytes()); }
        // Add the name length and no extra field - Purpose: Finish the shared part
        shared.extend_from_slice(&(name.len() as u16).to_le_bytes());
        // Add the extra length - Purpose: Zero
        shared.extend_from_slice(&[0, 0]);
        // Write the central entry - Purpose: It records where the local header starts
        directory.extend_from_slice(b"PK\x01\x02\x14\x00");
        // Add the shared fields - Purpose: Same as local
        directory.extend_from_slice(&shared);
        // Add comment, disk, attributes - Purpose: All zero
        directory.extend_from_slice(&[0; 10]);
        // Add the offset and name - Purpose: Point at the local header
        directory.extend_from_slice(&(file.len() as u32).to_le_bytes());
        // Add the name - Purpose: Identify the member
        directory.extend_from_slice(name.as_bytes());
        // Write the local header - Purpose: Then the member bytes
        file.extend_from_slice(b"PK\x03\x04");
        // Add shared fields, name and data - Purpose: Complete the local record
        file.extend_from_slice(&shared);
        // Add the name - Purpose: Must match the central one
        file.extend_from_slice(name.as_bytes());
        // Add the data - Purpose: Stored or compressed
        file.extend_from_slice(&stored);
    }
    // Remember where the directory starts - Purpose: The end record needs it
    let start = file.len() as u32;
    // Add the directory - Purpose: It follows the members
    file.extend_from_slice(&directory);
    // Write the end record - Purpose: Readers start here
    file.extend_from_slice(b"PK\x05\x06\x00\x00\x00\x00");
    // Add the counts - Purpose: Both equal the member count
    for _ in 0..2 { file.extend_from_slice(&(members.len() as u16).to_le_bytes()); }
    // Add the size and start - Purpose: Locate the directory
    for value in [directory.len() as u32, start] { file.extend_from_slice(&value.to_le_bytes()); }
    // Add the empty comment length - Purpose: Finish the archive
    file.extend_from_slice(&[0, 0]);
    // Return the archive - Purpose: Hand it to the test
    file
}

// Define a function called varint with a number - Purpose: The protobuf whole number encoding
pub fn varint(mut value: u64) -> Vec<u8> {
    // Prepare the bytes - Purpose: Seven bits each
    let mut bytes = Vec::new();
    // Loop block: while more than seven bits remain - Purpose: Set the continuation bit
    while value >= 128 { bytes.push((value as u8 & 127) | 128); value >>= 7; }
    // Add the last byte - Purpose: No continuation bit
    bytes.push(value as u8);
    // Return the bytes - Purpose: Hand them to the test
    bytes
}

// Define a function called field_bytes with a number and content - Purpose: A length-delimited protobuf field
pub fn field_bytes(number: u64, content: &[u8]) -> Vec<u8> {
    // Join tag, length and content - Purpose: Wire type two
    [varint(number * 8 + 2), varint(content.len() as u64), content.to_vec()].concat()
}

// Define a function called field_number with a number and value - Purpose: A whole number protobuf field
pub fn field_number(number: u64, value: u64) -> Vec<u8> {
    // Join tag and value - Purpose: Wire type zero
    [varint(number * 8), varint(value)].concat()
}

// Define a function called temporary_folder with a label - Purpose: A fresh folder for one test
pub fn temporary_folder(label: &str) -> PathBuf {
    // Build a unique path - Purpose: Process and label keep tests apart
    let path = std::env::temp_dir().join(format!("update_payload_inspector_{}_{label}", std::process::id()));
    // Remove leftovers - Purpose: Start clean
    let _ = std::fs::remove_dir_all(&path);
    // Create the folder - Purpose: Tests write into it
    std::fs::create_dir_all(&path).unwrap();
    // Return the path - Purpose: Hand it to the test
    path
}

// Define the constant called SCHEMA - Purpose: One small schema shared by the tests
pub const SCHEMA: &str = r#"{"schema_version":1,"maximum_message_bytes":4096,"tensors":[{"name":"layer.weight","shape":["*",2],"data_type":"F32","maximum_bytes":64},{"name":"layer.bias","shape":[2],"data_type":"F32","required":false}],"allowed_metadata":{"format":2},"protobuf_descriptor":{"tensor_field":1,"name_field":1,"data_type_field":2,"shape_field":3,"data_field":4,"data_type_names":{"float32":"F32"},"data_encoding":"raw","allowed_fields":{"2":8},"allowed_tensor_fields":{"5":16}}}"#;

// Define a function called clean_safetensors - Purpose: A message that keeps the promise
pub fn clean_safetensors() -> Vec<u8> {
    // Build one declared tensor - Purpose: Two by two numbers
    safetensors_bytes(r#"{"layer.weight":{"dtype":"F32","shape":[2,2],"data_offsets":[0,16]}}"#, &[0; 16])
}
