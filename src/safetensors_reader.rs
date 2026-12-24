// Import the schema helper - Purpose: Known types
use crate::schema_file::schema_file_element_size;
// Import the strict parser - Purpose: Repeated names are refused
use crate::strict_json::strict_json_parse;
// Import the message record - Purpose: The reader's output
use crate::tensor_message::{tensor_message_expected_length, Message, Metadata, ReadFailure, Scope, Tensor};
// Import the JSON value - Purpose: Header entries
use serde_json::Value;

// Define the largest header - Purpose: Bound the parse
const MAXIMUM_HEADER_BYTES: u64 = 16_777_216;

// Define a function called safetensors_reader_whitespace with the header - Purpose: Count whitespace outside texts, which the usual writer never produces
fn safetensors_reader_whitespace(header: &[u8]) -> u64 {
    // Prepare the state - Purpose: Inside a text or after a backslash
    let (mut inside, mut escaped, mut count) = (false, false, 0);
    // Loop block: for each byte, follow the text state - Purpose: Spaces inside names are fine
    for &byte in header {
        // Conditional block: inside a text - Purpose: Find its end
        if inside { if escaped { escaped = false; } else if byte == b'\\' { escaped = true; } else if byte == b'"' { inside = false; } }
        // Otherwise, a quote opens a text - Purpose: Track it
        else if byte == b'"' { inside = true; }
        // Otherwise, count whitespace - Purpose: It can carry data
        else if byte.is_ascii_whitespace() { count += 1; }
    }
    // Return the count - Purpose: Zero is normal
    count
}

// Define a function called safetensors_reader_numbers with a value - Purpose: A list of whole numbers or nothing
fn safetensors_reader_numbers(value: Option<&Value>) -> Option<Vec<u64>> {
    // Convert each item - Purpose: Any other kind fails
    value?.as_array()?.iter().map(Value::as_u64).collect()
}

// Define a function called safetensors_reader_entry with a name, entry and data length - Purpose: Turn one header entry into a tensor and its byte range
fn safetensors_reader_entry(name: &str, entry: &serde_json::Map<String, Value>, data_length: u64) -> Result<(Tensor, u64, u64), ReadFailure> {
    // Read the type - Purpose: Only known types have a size
    let data_type = entry.get("dtype").and_then(Value::as_str).filter(|t| schema_file_element_size(t).is_some()).ok_or(ReadFailure::Unreadable("a tensor has a missing or unknown data type"))?;
    // Read the shape - Purpose: Needed for arithmetic
    let shape = safetensors_reader_numbers(entry.get("shape")).ok_or(ReadFailure::Unreadable("a tensor shape is invalid"))?;
    // Read the offsets - Purpose: Where the numbers are
    let offsets = safetensors_reader_numbers(entry.get("data_offsets")).filter(|o| o.len() == 2 && o[0] <= o[1] && o[1] <= data_length).ok_or(ReadFailure::Unreadable("tensor offsets are invalid or pass the end of the file"))?;
    // Compute the size - Purpose: Offsets and shape must agree
    let byte_length = offsets[1] - offsets[0];
    // Conditional block: refuse disagreement or overflow - Purpose: A lying header is corrupt
    if tensor_message_expected_length(&shape, data_type) != Some(byte_length) { return Err(ReadFailure::Unreadable("a tensor shape does not match its byte length")); }
    // Return the tensor and range - Purpose: The range is used for coverage
    Ok((Tensor { name: name.into(), data_type: data_type.into(), shape, byte_length }, offsets[0], offsets[1]))
}

// Define a function called safetensors_reader_coverage with a message, ranges and data length - Purpose: Every data byte must belong to one tensor
fn safetensors_reader_coverage(message: &mut Message, mut ranges: Vec<(u64, u64)>, data_length: u64) -> Result<(), ReadFailure> {
    // Order the ranges - Purpose: Walk the data once
    ranges.sort_unstable();
    // Start at the beginning - Purpose: Track the covered end
    let mut end = 0;
    // Loop block: for each range, find gaps and overlaps - Purpose: Gaps hide bytes and overlaps are corrupt
    for (start, stop) in ranges {
        // Conditional block: refuse overlap of non-empty ranges - Purpose: The format forbids it
        if start < end && stop > start { return Err(ReadFailure::Unreadable("two tensors overlap")); }
        // Conditional block: record a gap - Purpose: Uncovered bytes
        if start > end { message.tensor_message_extra(format!("data byte {end}"), "uncovered_bytes", start - end)?; }
        // Advance - Purpose: Keep the furthest end
        end = end.max(stop);
    }
    // Conditional block: record trailing bytes - Purpose: After the last tensor
    if data_length > end { message.tensor_message_extra(format!("data byte {end}"), "uncovered_bytes", data_length - end)?; }
    // Return success - Purpose: All bytes accounted
    Ok(())
}

// Define a function called safetensors_reader_read with bytes - Purpose: Read header and lengths, never the numbers
pub fn safetensors_reader_read(bytes: &[u8]) -> Result<Message, ReadFailure> {
    // Read the header length - Purpose: The first eight bytes
    let first: [u8; 8] = bytes.get(..8).and_then(|s| s.try_into().ok()).ok_or(ReadFailure::Unreadable("the file is shorter than eight bytes"))?;
    // Convert it - Purpose: Little endian
    let header_length = u64::from_le_bytes(first);
    // Conditional block: check before using - Purpose: Hostile sizes are refused
    if header_length > MAXIMUM_HEADER_BYTES || header_length > (bytes.len() - 8) as u64 { return Err(ReadFailure::Unreadable("the claimed header length is too large")); }
    // Split header and data - Purpose: Safe after the check
    let (header, data) = bytes[8..].split_at(header_length as usize);
    // Conditional block: the header must start an object - Purpose: As the format requires
    if header.first() != Some(&b'{') { return Err(ReadFailure::Unreadable("the header does not start with an object")); }
    // Parse strictly - Purpose: Repeated names are refused
    let value = strict_json_parse(header).map_err(|_| ReadFailure::Unreadable("the header is not valid JSON or repeats a key"))?;
    // Take the object - Purpose: Entries by name
    let object = value.as_object().ok_or(ReadFailure::Unreadable("the header is not an object"))?;
    // Prepare the record - Purpose: Filled below
    let mut message = Message { container: "safetensors", ..Message::default() };
    // Find the padding - Purpose: Only a few spaces align the data
    let padding = header.iter().rev().take_while(|&&b| b == b' ').count();
    // Conditional block: long padding can carry data - Purpose: Alignment needs under eight
    if padding > 7 { message.tensor_message_extra("header", "header_padding", padding as u64)?; }
    // Count other whitespace - Purpose: The usual writer adds none
    let spaces = safetensors_reader_whitespace(&header[..header.len() - padding]);
    // Conditional block: record it - Purpose: It can carry data
    if spaces > 0 { message.tensor_message_extra("header", "header_whitespace", spaces)?; }
    // Prepare the ranges - Purpose: Coverage check
    let mut ranges = Vec::new();
    // Loop block: for each entry, read metadata or a tensor - Purpose: Nothing is skipped
    for (name, entry) in object {
        // Get the entry object - Purpose: Every entry is an object
        let entry = entry.as_object().ok_or(ReadFailure::Unreadable("a header entry is not an object"))?;
        // Conditional block: metadata - Purpose: Record key and length only
        if name == "__metadata__" {
            // Loop block: for each metadata pair - Purpose: Values must be text
            for (key, value) in entry {
                // Take the text - Purpose: The format allows only text
                let text = value.as_str().ok_or(ReadFailure::Unreadable("a metadata value is not text"))?;
                // Record it - Purpose: Judged by the allow list
                message.metadata.push(Metadata { scope: Scope::Header, key: key.clone(), bytes: text.len() as u64 });
            }
            // Go to the next entry - Purpose: Metadata is not a tensor
            continue;
        }
        // Loop block: record unknown keys - Purpose: Extra fields
        for (key, value) in entry.iter().filter(|(k, _)| !["dtype", "shape", "data_offsets"].contains(&k.as_str())) { message.tensor_message_extra(format!("{name}/{key}"), "unknown_header_key", value.to_string().len() as u64)?; }
        // Read the tensor - Purpose: Checked arithmetic
        let (tensor, start, stop) = safetensors_reader_entry(name, entry, data.len() as u64)?;
        // Keep the range - Purpose: Coverage
        ranges.push((start, stop));
        // Add the tensor - Purpose: Judged later
        message.tensor_message_add(tensor)?;
    }
    // Check coverage - Purpose: Find hidden bytes
    safetensors_reader_coverage(&mut message, ranges, data.len() as u64)?;
    // Return the record - Purpose: Ready to judge
    Ok(message)
}
