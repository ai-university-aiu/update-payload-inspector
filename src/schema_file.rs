// Import the failures - Purpose: Schema mistakes are configuration errors
use crate::error_model::ToolError;
// Import the strict parser - Purpose: Refuse repeated keys
use crate::strict_json::strict_json_parse;
// Import the serde derive - Purpose: Read the schema into records
use serde::Deserialize;
// Import the ordered map - Purpose: Stable order
use std::collections::{BTreeMap, BTreeSet};

// Define the largest schema - Purpose: Bound the input
pub const MAXIMUM_SCHEMA_BYTES: u64 = 1_048_576;
// Define the largest allowed message limit - Purpose: Bound memory use
pub const MAXIMUM_MESSAGE_CEILING: u64 = 1_073_741_824;
// Define the known data types with their sizes in bytes - Purpose: Length arithmetic
pub const DATA_TYPES: [(&str, u64); 14] = [("BOOL", 1), ("U8", 1), ("I8", 1), ("U16", 2), ("I16", 2), ("U32", 4), ("I32", 4), ("U64", 8), ("I64", 8), ("F16", 2), ("BF16", 2), ("F32", 4), ("F64", 8), ("C64", 8)];

// Define a function called schema_file_element_size with a data type - Purpose: Bytes per number, if the type is known
pub fn schema_file_element_size(data_type: &str) -> Option<u64> {
    // Look the type up - Purpose: One table serves every reader
    DATA_TYPES.iter().find(|entry| entry.0 == data_type).map(|entry| entry.1)
}

// Define the tensor rule record - Purpose: One declared tensor
#[derive(Debug, Clone, Deserialize)]
// Refuse unknown fields - Purpose: A misspelled limit must not be ignored
#[serde(deny_unknown_fields)]
// Define the structure called TensorRule - Purpose: What one tensor may look like
pub struct TensorRule {
    // Field holding the name - Purpose: Match by exact name
    pub name: String,
    // Field holding the shape - Purpose: Numbers or the wildcard
    pub shape: Vec<serde_json::Value>,
    // Field holding the data type - Purpose: Canonical type name
    pub data_type: String,
    // Field holding the byte limit - Purpose: Optional per tensor limit
    pub maximum_bytes: Option<u64>,
    // Field holding the required flag - Purpose: Absent means required
    #[serde(default = "schema_file_default_required")]
    // Field holding the flag - Purpose: Partial updates set it to false
    pub required: bool,
}

// Define a function called schema_file_default_required - Purpose: A declared tensor is expected unless said otherwise
fn schema_file_default_required() -> bool { true }

// Define the descriptor record - Purpose: Where protobuf keeps each thing
#[derive(Debug, Clone, Deserialize)]
// Refuse unknown fields - Purpose: Catch misspellings
#[serde(deny_unknown_fields)]
// Define the structure called ProtobufDescriptor - Purpose: Field numbers and encodings
pub struct ProtobufDescriptor {
    // Field holding the tensor record number - Purpose: Find tensors
    pub tensor_field: u64,
    // Field holding the name number - Purpose: Find the name
    pub name_field: u64,
    // Field holding the type number - Purpose: Find the data type
    pub data_type_field: u64,
    // Field holding the shape number - Purpose: Find the shape
    pub shape_field: u64,
    // Field holding the data number - Purpose: Find the numbers
    pub data_field: u64,
    // Field holding the type names - Purpose: Translate to canonical types
    pub data_type_names: BTreeMap<String, String>,
    // Field holding the encoding - Purpose: raw or npy
    pub data_encoding: String,
    // Field holding allowed message extras - Purpose: Field number to byte limit
    #[serde(default)]
    // Field holding the map - Purpose: For example a round number
    pub allowed_fields: BTreeMap<String, u64>,
    // Field holding allowed tensor extras - Purpose: Field number to byte limit
    #[serde(default)]
    // Field holding the map - Purpose: For example a serialization kind
    pub allowed_tensor_fields: BTreeMap<String, u64>,
}

// Define the schema record - Purpose: The whole declaration
#[derive(Debug, Clone, Deserialize)]
// Refuse unknown fields - Purpose: Catch misspellings
#[serde(deny_unknown_fields)]
// Define the structure called Schema - Purpose: What a message may contain
pub struct Schema {
    // Field holding the version - Purpose: Only one is known
    pub schema_version: u64,
    // Field holding the total limit - Purpose: Bounds file and unpacked size
    pub maximum_message_bytes: u64,
    // Field holding the tensors - Purpose: The allow list
    pub tensors: Vec<TensorRule>,
    // Field holding allowed metadata - Purpose: Key to byte limit
    #[serde(default)]
    // Field holding the map - Purpose: Declared extras
    pub allowed_metadata: BTreeMap<String, u64>,
    // Field holding the descriptor - Purpose: Only protobuf needs it
    pub protobuf_descriptor: Option<ProtobufDescriptor>,
}

// Define a function called schema_file_check_descriptor with a descriptor - Purpose: Refuse a descriptor that is ambiguous
fn schema_file_check_descriptor(descriptor: &ProtobufDescriptor) -> Result<(), &'static str> {
    // Gather the tensor record numbers - Purpose: They must all differ
    let numbers = [descriptor.name_field, descriptor.data_type_field, descriptor.shape_field, descriptor.data_field];
    // Conditional block: numbers must differ and be positive - Purpose: Ambiguity would hide content
    if BTreeSet::from(numbers).len() != 4 || numbers.contains(&0) || descriptor.tensor_field == 0 { return Err("protobuf field numbers must be positive and different"); }
    // Conditional block: only two encodings exist - Purpose: Refuse the rest
    if descriptor.data_encoding != "raw" && descriptor.data_encoding != "npy" { return Err("data_encoding must be raw or npy"); }
    // Conditional block: type names must map to known types - Purpose: No silent mismatch
    if descriptor.data_type_names.values().any(|name| schema_file_element_size(name).is_none()) { return Err("data_type_names must map to known data types"); }
    // Loop block: for each allowed number, check it - Purpose: Extras must not shadow real fields
    for (map, taken) in [(&descriptor.allowed_fields, &[descriptor.tensor_field][..]), (&descriptor.allowed_tensor_fields, &numbers[..])] {
        // Conditional block: each key is a fresh positive number - Purpose: Clear meaning
        if map.keys().any(|key| key.parse::<u64>().map(|n| n == 0 || taken.contains(&n) || n.to_string() != *key).unwrap_or(true)) { return Err("allowed field keys must be field numbers not already used"); }
    }
    // Return success - Purpose: The descriptor is clear
    Ok(())
}

// Define a function called schema_file_validate with a schema - Purpose: Rules that the record types cannot express
fn schema_file_validate(schema: &Schema) -> Result<(), &'static str> {
    // Conditional block: the version must be known - Purpose: Refuse the future
    if schema.schema_version != 1 { return Err("schema_version must be 1"); }
    // Conditional block: the limit must be sensible - Purpose: Bound memory
    if schema.maximum_message_bytes == 0 || schema.maximum_message_bytes > MAXIMUM_MESSAGE_CEILING { return Err("maximum_message_bytes must be from 1 to 1073741824"); }
    // Conditional block: something must be declared - Purpose: An empty list allows nothing useful
    if schema.tensors.is_empty() { return Err("tensors must not be empty"); }
    // Prepare the name set - Purpose: Find repeats
    let mut names = BTreeSet::new();
    // Loop block: for each tensor rule, check it - Purpose: Each must be usable
    for rule in &schema.tensors {
        // Conditional block: names are unique and present - Purpose: One rule per name
        if rule.name.is_empty() || !names.insert(&rule.name) { return Err("tensor names must be present and different"); }
        // Conditional block: the type is known - Purpose: Size arithmetic needs it
        if schema_file_element_size(&rule.data_type).is_none() { return Err("unknown data_type"); }
        // Conditional block: each direction is a number or the wildcard - Purpose: Nothing else has a meaning
        if rule.shape.iter().any(|d| !d.is_u64() && d.as_str() != Some("*")) { return Err("shape items must be whole numbers or \"*\""); }
    }
    // Conditional block: check the descriptor when present - Purpose: Same strictness
    if let Some(descriptor) = &schema.protobuf_descriptor { schema_file_check_descriptor(descriptor)?; }
    // Return success - Purpose: The schema is usable
    Ok(())
}

// Define a function called schema_file_parse with bytes - Purpose: Turn the file into a validated schema
pub fn schema_file_parse(bytes: &[u8]) -> Result<Schema, ToolError> {
    // Define the failure builder - Purpose: One wording for every schema mistake
    let fail = |reason: String| ToolError::Configuration(format!("the schema is invalid: {reason}"));
    // Conditional block: bound the size - Purpose: Check before parsing
    if bytes.len() as u64 > MAXIMUM_SCHEMA_BYTES { return Err(fail("it is larger than 1048576 bytes".into())); }
    // Parse strictly - Purpose: Repeated keys are refused
    let value = strict_json_parse(bytes).map_err(fail)?;
    // Build the record - Purpose: Unknown fields are refused
    let schema: Schema = serde_json::from_value(value).map_err(|error| fail(error.to_string()))?;
    // Apply the remaining rules - Purpose: Complete validation
    schema_file_validate(&schema).map_err(|reason| fail(reason.into()))?;
    // Return the schema - Purpose: Ready to use
    Ok(schema)
}
