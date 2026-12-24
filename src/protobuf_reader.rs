// Import the array reader - Purpose: The npy encoding
use crate::npy_reader::npy_reader_read;
// Import the schema types - Purpose: The descriptor
use crate::schema_file::ProtobufDescriptor;
// Import the message record - Purpose: The reader's output
use crate::tensor_message::{tensor_message_expected_length, Message, Metadata, ReadFailure, Scope, Tensor};

// Define the failure for damage - Purpose: One wording
const DAMAGED: ReadFailure = ReadFailure::Unreadable("the protobuf message is damaged or uses groups");

// Define one field value - Purpose: A number or a run of bytes
enum Value<'a> { Number(u64), Bytes(&'a [u8]), Fixed }

// Define one field - Purpose: Number, value and size on the wire
struct Field<'a> { number: u64, value: Value<'a>, size: u64 }

// Define a function called protobuf_reader_varint with bytes - Purpose: Read one number and notice padded forms
fn protobuf_reader_varint(bytes: &mut &[u8], padded: &mut u64) -> Result<u64, ReadFailure> {
    // Prepare the total - Purpose: Seven bits at a time
    let mut total = 0u64;
    // Loop block: for at most ten bytes - Purpose: The longest legal number
    for index in 0..10 {
        // Take one byte - Purpose: Truncation is damage
        let (&byte, rest) = bytes.split_first().ok_or(DAMAGED)?;
        // Advance - Purpose: Consume it
        *bytes = rest;
        // Conditional block: the tenth byte holds one bit - Purpose: Refuse overflow
        if index == 9 && byte > 1 { return Err(DAMAGED); }
        // Add the bits - Purpose: Little endian groups
        total |= u64::from(byte & 127) << (7 * index);
        // Conditional block: the last byte - Purpose: A zero last byte after others is padding
        if byte < 128 { if index > 0 && byte == 0 { *padded += 1; } return Ok(total); }
    }
    // Return damage - Purpose: Too long
    Err(DAMAGED)
}

// Define a function called protobuf_reader_fields with bytes - Purpose: Split a message into its fields
fn protobuf_reader_fields<'a>(mut bytes: &'a [u8], padded: &mut u64) -> Result<Vec<Field<'a>>, ReadFailure> {
    // Prepare the list - Purpose: In wire order
    let mut fields = Vec::new();
    // Loop block: until the bytes are used - Purpose: Every byte belongs to a field
    while !bytes.is_empty() {
        // Conditional block: bound the count - Purpose: Hostile input
        if fields.len() >= 500_000 { return Err(ReadFailure::Unreadable("too many protobuf fields")); }
        // Remember the start - Purpose: Measure the field
        let before = bytes.len();
        // Read the tag - Purpose: Number and wire type
        let tag = protobuf_reader_varint(&mut bytes, padded)?;
        // Read the value by wire type - Purpose: Groups are refused
        let value = match tag & 7 {
            // Arm for numbers - Purpose: Varint
            0 => Value::Number(protobuf_reader_varint(&mut bytes, padded)?),
            // Arm for fixed and length types - Purpose: A counted run
            kind @ (1 | 2 | 5) => {
                // Find the length - Purpose: Eight, four or claimed
                let length = match kind { 1 => 8, 5 => 4, _ => protobuf_reader_varint(&mut bytes, padded)? };
                // Conditional block: check before using - Purpose: Hostile length
                if length > bytes.len() as u64 { return Err(DAMAGED); }
                // Split the run - Purpose: Consume it
                let (run, rest) = bytes.split_at(length as usize);
                // Advance - Purpose: Next field
                bytes = rest;
                // Keep the kind - Purpose: Fixed numbers are not text
                if kind == 2 { Value::Bytes(run) } else { Value::Fixed }
            }
            // Arm for the rest - Purpose: Damage
            _ => return Err(DAMAGED),
        };
        // Conditional block: field number zero is illegal - Purpose: Damage
        if tag >> 3 == 0 { return Err(DAMAGED); }
        // Add the field - Purpose: Judged by the caller
        fields.push(Field { number: tag >> 3, value, size: (before - bytes.len()) as u64 });
    }
    // Return the fields - Purpose: Done
    Ok(fields)
}

// Define a function called protobuf_reader_read_tensor with a record - Purpose: Read one tensor record
fn protobuf_reader_read_tensor(record: &[u8], descriptor: &ProtobufDescriptor, message: &mut Message, padded: &mut u64) -> Result<(), ReadFailure> {
    // Prepare the parts - Purpose: Each single part may appear once
    let (mut name, mut kind, mut data, mut shape, mut extras) = (None, None, None, Vec::new(), Vec::new());
    // Prepare the seen extras - Purpose: Each declared extra may appear once in a record
    let mut seen = std::collections::BTreeSet::new();
    // Loop block: for each field, place it - Purpose: Nothing is skipped
    for field in protobuf_reader_fields(record, padded)? {
        // Conditional block: choose by number and value kind - Purpose: Wrong kinds are unknown
        match (field.number, field.value) {
            // Arm for the name - Purpose: Text once
            (n, Value::Bytes(run)) if n == descriptor.name_field && name.is_none() => name = Some(std::str::from_utf8(run).map_err(|_| DAMAGED)?.to_string()),
            // Arm for a text type - Purpose: Once
            (n, Value::Bytes(run)) if n == descriptor.data_type_field && kind.is_none() => kind = Some(std::str::from_utf8(run).map_err(|_| DAMAGED)?.to_string()),
            // Arm for a numbered type - Purpose: Once
            (n, Value::Number(code)) if n == descriptor.data_type_field && kind.is_none() => kind = Some(code.to_string()),
            // Arm for the data - Purpose: Once
            (n, Value::Bytes(run)) if n == descriptor.data_field && data.is_none() => data = Some(run),
            // Arm for one unpacked direction - Purpose: Repeated numbers
            (n, Value::Number(length)) if n == descriptor.shape_field => shape.push(length),
            // Arm for packed directions - Purpose: Numbers in one run
            (n, Value::Bytes(mut run)) if n == descriptor.shape_field => while !run.is_empty() { shape.push(protobuf_reader_varint(&mut run, padded)?); },
            // Arm for a declared extra sent again - Purpose: A small allowance must not repeat
            (n, _) if seen.contains(&n) => extras.push((n, "repeated_field", field.size)),
            // Arm for repeats of single parts - Purpose: The last value would hide the first
            (n, _) if [descriptor.name_field, descriptor.data_type_field, descriptor.data_field].contains(&n) => extras.push((n, "repeated_field", field.size)),
            // Arm for declared extras - Purpose: Judged by the allow list
            (n, _) if descriptor.allowed_tensor_fields.contains_key(&n.to_string()) && seen.insert(n) => message.metadata.push(Metadata { scope: Scope::TensorField, key: n.to_string(), bytes: field.size }),
            // Arm for everything else - Purpose: Unknown content
            (n, _) => extras.push((n, "unknown_field", field.size)),
        }
    }
    // Take the name - Purpose: An absent name matches no rule
    let name = name.unwrap_or_default();
    // Loop block: record the extras under the name - Purpose: Say where
    for (number, what, size) in extras { message.tensor_message_extra(format!("{name}/field {number}"), what, size)?; }
    // Translate the type - Purpose: Unmapped codes are unknown
    let data_type = kind.and_then(|k| descriptor.data_type_names.get(&k).cloned()).unwrap_or_else(|| "unknown".into());
    // Take the data - Purpose: Absent means empty
    let data = data.unwrap_or_default();
    // Conditional block: check the inside of the data - Purpose: It must be exactly what was declared
    if descriptor.data_encoding == "npy" {
        // Read the inner array - Purpose: Same strictness as npz
        let array = npy_reader_read(data)?;
        // Conditional block: inner and outer must agree and hold nothing more - Purpose: No second story
        if array.numeric.as_ref().map(|(t, s)| (*t, s)) != Some((data_type.as_str(), &shape)) || array.surplus_bytes + array.long_padding > 0 { message.tensor_message_extra(format!("{name}/data"), "embedded_array_mismatch", data.len() as u64)?; }
    }
    // Conditional block: plain numbers must fill the shape exactly - Purpose: Skip unknown types, which are already findings
    if descriptor.data_encoding == "raw" && data_type != "unknown" && tensor_message_expected_length(&shape, &data_type) != Some(data.len() as u64) {
        // Record the disagreement - Purpose: Longer data can carry anything
        message.tensor_message_extra(format!("{name}/data"), "data_length_mismatch", data.len() as u64)?;
    }
    // Add the tensor with its real size - Purpose: Limits apply to what was sent
    message.tensor_message_add(Tensor { name, data_type, shape, byte_length: data.len() as u64 })
}

// Define a function called protobuf_reader_read with bytes and a descriptor - Purpose: Read a whole protobuf message
pub fn protobuf_reader_read(bytes: &[u8], descriptor: &ProtobufDescriptor) -> Result<Message, ReadFailure> {
    // Prepare the record and the padding count - Purpose: Filled below
    let (mut message, mut padded) = (Message { container: "protobuf", ..Message::default() }, 0);
    // Prepare the seen extras - Purpose: Each declared extra may appear once
    let mut seen = std::collections::BTreeSet::new();
    // Loop block: for each field, place it - Purpose: Nothing is skipped
    for field in protobuf_reader_fields(bytes, &mut padded)? {
        // Conditional block: choose by number - Purpose: Tensor, declared extra or unknown
        match field.value {
            // Arm for a tensor record - Purpose: Read inside
            Value::Bytes(record) if field.number == descriptor.tensor_field => protobuf_reader_read_tensor(record, descriptor, &mut message, &mut padded)?,
            // Arm for a declared extra - Purpose: Judged by the allow list
            _ if descriptor.allowed_fields.contains_key(&field.number.to_string()) && seen.insert(field.number) => message.metadata.push(Metadata { scope: Scope::MessageField, key: field.number.to_string(), bytes: field.size }),
            // Arm for a declared extra sent again - Purpose: A small allowance must not repeat
            _ if seen.contains(&field.number) => message.tensor_message_extra(format!("field {}", field.number), "repeated_field", field.size)?,
            // Arm for everything else - Purpose: Unknown content
            _ => message.tensor_message_extra(format!("field {}", field.number), "unknown_field", field.size)?,
        }
        // Conditional block: bound the extras - Purpose: Hostile input
        if message.metadata.len() > 100_000 { return Err(ReadFailure::Unreadable("too many extra fields")); }
    }
    // Conditional block: record padded numbers - Purpose: Longer encodings can carry data
    if padded > 0 { message.tensor_message_extra("message", "non_minimal_number", padded)?; }
    // Return the record - Purpose: Ready to judge
    Ok(message)
}
