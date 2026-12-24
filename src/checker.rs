// Import the failures - Purpose: Stop the run when needed
use crate::error_model::ToolError;
// Import the schema types - Purpose: The rules
use crate::schema_file::{Schema, TensorRule};
// Import the storage door - Purpose: Captures come through it
use crate::storage::Storage;
// Import the message record - Purpose: What is judged
use crate::tensor_message::{tensor_message_read, Message, ReadFailure, Scope, Tensor};
// Import the serde derive - Purpose: The report is written as JSON
use serde::Serialize;
// Import the ordered set - Purpose: Find repeated names
use std::collections::{BTreeMap, BTreeSet};

// Define the most messages in one run - Purpose: Bound the work
pub const MAXIMUM_MESSAGES: usize = 100_000;
// Define the most violations listed per message - Purpose: Bound the report
pub const MAXIMUM_LISTED: usize = 1000;
// Define the statement of the limit - Purpose: Every report carries it
pub const LIMITATION: &str = "This tool cannot detect data hidden inside the numbers of a tensor that has a declared name, shape and data type, and it does not show that weight updates leak no information.";

// Define one violation - Purpose: Message, rule, item and detail
#[derive(Debug, Clone, Serialize)]
// Define the structure called Violation - Purpose: One broken rule
pub struct Violation { pub message: String, pub rule: String, pub item: String, pub detail: String }

// Define one unreadable message - Purpose: Name and fixed reason
#[derive(Debug, Clone, Serialize)]
// Define the structure called Unreadable - Purpose: What could not be judged
pub struct Unreadable { pub message: String, pub reason: String }

// Define the report - Purpose: The whole verdict
#[derive(Debug, Serialize)]
// Define the structure called Report - Purpose: Written as JSON or text
pub struct Report {
    // Field holding the version - Purpose: Readers of the report
    pub report_version: u64,
    // Field holding the tool name - Purpose: Identify the source
    pub tool: &'static str,
    // Field holding the verdict - Purpose: pass, fail or unreadable
    pub verdict: &'static str,
    // Field holding the count checked - Purpose: Evidence of coverage
    pub messages_checked: u64,
    // Field holding the violations - Purpose: Findings
    pub violations: Vec<Violation>,
    // Field holding the count left out - Purpose: Never cut silently
    pub violations_omitted: u64,
    // Field holding unreadable messages - Purpose: Never cut silently
    pub unreadable: Vec<Unreadable>,
    // Field holding loose rules - Purpose: Show where the schema is weak
    pub loose_rules: Vec<String>,
    // Field holding the limit statement - Purpose: Honest claim
    pub limitation: &'static str,
}

// Define a function called checker_short_name with a name - Purpose: A name is shown cut and free of control characters
pub fn checker_short_name(name: &str) -> String {
    // Keep two hundred characters - Purpose: A long name must not carry a table into the report
    name.chars().take(200).map(|c| if c.is_control() { '?' } else { c }).collect()
}

// Define a function called checker_loose_rules with a schema - Purpose: List everything that widens the allow list
pub fn checker_loose_rules(schema: &Schema) -> Vec<String> {
    // Prepare the list - Purpose: Filled in schema order
    let mut loose = Vec::new();
    // Loop block: for each rule, note wildcards and missing limits - Purpose: Say where it is weak
    for rule in &schema.tensors {
        // Loop block: note each wildcard direction - Purpose: Any length is allowed there
        for (index, _) in rule.shape.iter().enumerate().filter(|(_, d)| d.is_string()) { loose.push(format!("tensor {} direction {} may have any length", rule.name, index + 1)); }
        // Conditional block: note a missing limit - Purpose: Only the message limit applies
        if rule.maximum_bytes.is_none() { loose.push(format!("tensor {} has no byte limit of its own", rule.name)); }
    }
    // Loop block: note allowed metadata - Purpose: Free content up to the limit
    for (key, bytes) in &schema.allowed_metadata { loose.push(format!("metadata {key} may hold up to {bytes} bytes of anything")); }
    // Conditional block: note allowed protobuf extras - Purpose: Free content up to the limit
    if let Some(descriptor) = &schema.protobuf_descriptor {
        // Loop block: for each allowed field - Purpose: Both places
        for (place, map) in [("message", &descriptor.allowed_fields), ("tensor", &descriptor.allowed_tensor_fields)] {
            // Add one line each - Purpose: Show the size
            for (key, bytes) in map { loose.push(format!("protobuf {place} field {key} may hold up to {bytes} bytes of anything")); }
        }
    }
    // Return the list - Purpose: Part of the report
    loose
}

// Define a function called checker_judge_tensor with a tensor and rule - Purpose: Type, shape and size
fn checker_judge_tensor(tensor: &Tensor, rule: &TensorRule, found: &mut Vec<(&'static str, String, String)>) {
    // Name the item - Purpose: Cut safely
    let item = checker_short_name(&tensor.name);
    // Conditional block: type - Purpose: Exact match
    if tensor.data_type != rule.data_type { found.push(("wrong_data_type", item.clone(), format!("expected {}, found {}", rule.data_type, tensor.data_type))); }
    // Compare shapes - Purpose: A wildcard matches any one length
    let fits = tensor.shape.len() == rule.shape.len() && tensor.shape.iter().zip(&rule.shape).all(|(length, want)| want.is_string() || want.as_u64() == Some(*length));
    // Conditional block: shape - Purpose: Report numbers, not values
    if !fits { found.push(("wrong_shape", item.clone(), format!("expected {}, found {} directions {:?}", serde_json::Value::from(rule.shape.clone()), tensor.shape.len(), &tensor.shape[..tensor.shape.len().min(16)]))); }
    // Conditional block: size - Purpose: The tensor limit
    if let Some(limit) = rule.maximum_bytes.filter(|&limit| tensor.byte_length > limit) { found.push(("tensor_too_large", item, format!("{} bytes, limit {limit}", tensor.byte_length))); }
}

// Define a function called checker_check_message with a message and schema - Purpose: List every broken rule of one message
pub fn checker_check_message(message: &Message, schema: &Schema) -> Vec<(&'static str, String, String)> {
    // Index the rules - Purpose: Find by name
    let rules: BTreeMap<&str, &TensorRule> = schema.tensors.iter().map(|rule| (rule.name.as_str(), rule)).collect();
    // Prepare the findings and seen names - Purpose: Filled below
    let (mut found, mut seen) = (Vec::new(), BTreeSet::new());
    // Loop block: record every extra - Purpose: Never allowed
    for extra in &message.extra_items { found.push(("non_tensor_content", checker_short_name(&extra.item), format!("{}, {} bytes", extra.kind, extra.bytes))); }
    // Loop block: judge metadata against its allow list - Purpose: Declared extras only, within limits
    for entry in &message.metadata {
        // Find the allow list for the place - Purpose: Three places
        let limit = match entry.scope { Scope::Header => schema.allowed_metadata.get(&entry.key), Scope::MessageField => schema.protobuf_descriptor.as_ref().and_then(|d| d.allowed_fields.get(&entry.key)), Scope::TensorField => schema.protobuf_descriptor.as_ref().and_then(|d| d.allowed_tensor_fields.get(&entry.key)) };
        // Conditional block: undeclared or too long - Purpose: Both are findings
        if limit.is_none_or(|&limit| entry.bytes > limit) { found.push(("non_tensor_content", checker_short_name(&entry.key), format!("{}, {} bytes", if limit.is_none() { "undeclared_metadata" } else { "oversize_metadata" }, entry.bytes))); }
    }
    // Loop block: judge every tensor - Purpose: Allow list
    for tensor in &message.tensors {
        // Conditional block: a second tensor of a name - Purpose: It could hide a table
        if !seen.insert(tensor.name.as_str()) { found.push(("non_tensor_content", checker_short_name(&tensor.name), format!("repeated_tensor_name, {} bytes", tensor.byte_length))); continue; }
        // Conditional block: judge or refuse - Purpose: Undeclared names fail
        match rules.get(tensor.name.as_str()) { Some(rule) => checker_judge_tensor(tensor, rule, &mut found), None => found.push(("undeclared_tensor", checker_short_name(&tensor.name), format!("{}, {} bytes", tensor.data_type, tensor.byte_length))) }
    }
    // Loop block: find missing required tensors - Purpose: The promise names them
    for rule in schema.tensors.iter().filter(|rule| rule.required && !seen.contains(rule.name.as_str())) { found.push(("missing_tensor", checker_short_name(&rule.name), "required by the schema".into())); }
    // Return the findings - Purpose: In a stable order
    found
}

// Define a function called checker_run_check with storage, schema and location - Purpose: Judge every captured message
pub fn checker_run_check(storage: &dyn Storage, schema: &Schema, location: &str) -> Result<Report, ToolError> {
    // List the captures - Purpose: Find the messages
    let mut listed = storage.storage_list(location)?;
    // Conditional block: nothing to check - Purpose: That is not a pass
    if listed.is_empty() { return Err(ToolError::Unreadable("the messages location holds no files".into())); }
    // Conditional block: bound the count - Purpose: Limit the work
    if listed.len() > MAXIMUM_MESSAGES { return Err(ToolError::Unreadable("the messages location holds more than 100000 files".into())); }
    // Order by name - Purpose: Deterministic reports
    listed.sort_by(|a, b| a.name.cmp(&b.name));
    // Prepare the report - Purpose: Filled below
    let mut report = Report { report_version: 1, tool: "update_payload_inspector", verdict: "pass", messages_checked: 0, violations: Vec::new(), violations_omitted: 0, unreadable: Vec::new(), loose_rules: checker_loose_rules(schema), limitation: LIMITATION };
    // Loop block: for each message, size, read and judge - Purpose: One bad message never hides the others
    for entry in &listed {
        // Name the message - Purpose: Relative and cut
        let name = checker_short_name(&entry.name);
        // Name the limit - Purpose: Used twice
        let limit = schema.maximum_message_bytes;
        // Define the too large finding - Purpose: File size and unpacked size share it
        let too_large = |bytes: u64| vec![("message_too_large", "message".to_string(), format!("{bytes} bytes, limit {limit}"))];
        // Judge the message - Purpose: Size is asked before reading
        let outcome = storage.storage_size(&entry.location).and_then(|size| {
            // Conditional block: too large to read - Purpose: Never read it
            if size > limit { return Ok(Ok(too_large(size))); }
            // Read within the limit - Purpose: The file may have grown
            let bytes = storage.storage_read(&entry.location, limit)?;
            // Turn bytes into findings - Purpose: Read then judge
            Ok(match tensor_message_read(&entry.name, &bytes, schema.protobuf_descriptor.as_ref(), limit) { Ok(message) => Ok(checker_check_message(&message, schema)), Err(ReadFailure::TooLarge(total)) => Ok(too_large(total)), Err(ReadFailure::Unreadable(reason)) => Err(reason.to_string()) })
        });
        // Conditional block: file the outcome - Purpose: Findings or unreadable
        match outcome.unwrap_or_else(|error| Err(error.error_model_reason().to_string())) {
            // Arm for a judged message - Purpose: Count and keep findings
            Ok(mut found) => {
                // Count it - Purpose: Evidence
                report.messages_checked += 1;
                // Count what is left out - Purpose: Never cut silently
                report.violations_omitted += found.len().saturating_sub(MAXIMUM_LISTED) as u64;
                // Cut the list - Purpose: Bounded report
                found.truncate(MAXIMUM_LISTED);
                // Keep the findings - Purpose: With the message name
                report.violations.extend(found.into_iter().map(|(rule, item, detail)| Violation { message: name.clone(), rule: rule.into(), item, detail }));
            }
            // Arm for an unreadable message - Purpose: Record the reason
            Err(reason) => report.unreadable.push(Unreadable { message: name, reason }),
        }
    }
    // Set the verdict - Purpose: Unreadable outranks findings
    report.verdict = if !report.unreadable.is_empty() { "unreadable" } else if !report.violations.is_empty() { "fail" } else { "pass" };
    // Return the report - Purpose: The caller writes it
    Ok(report)
}
