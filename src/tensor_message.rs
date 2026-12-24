// Import the schema types - Purpose: Protobuf needs the descriptor
use crate::schema_file::{schema_file_element_size, ProtobufDescriptor};

// Define the most tensors in one message - Purpose: Bound the work
pub const MAXIMUM_TENSORS: usize = 100_000;

// Define the tensor record - Purpose: Facts about one tensor, never its values
#[derive(Debug, Clone, PartialEq)]
// Define the structure called Tensor - Purpose: Name, type, shape and size
pub struct Tensor {
    // Field holding the name - Purpose: Match the schema
    pub name: String,
    // Field holding the data type - Purpose: Canonical name or unknown
    pub data_type: String,
    // Field holding the shape - Purpose: One length per direction
    pub shape: Vec<u64>,
    // Field holding the size - Purpose: Byte limit
    pub byte_length: u64,
}

// Define where a declared extra lives - Purpose: Each place has its own allow list
#[derive(Debug, Clone, Copy, PartialEq)]
// Define the enumeration called Scope - Purpose: Header, message field or tensor field
pub enum Scope { Header, MessageField, TensorField }

// Define the metadata record - Purpose: Something that may be allowed by name
#[derive(Debug, Clone, PartialEq)]
// Define the structure called Metadata - Purpose: Key and length, never the value
pub struct Metadata { pub scope: Scope, pub key: String, pub bytes: u64 }

// Define the extra item record - Purpose: Something that is never allowed
#[derive(Debug, Clone, PartialEq)]
// Define the structure called ExtraItem - Purpose: Where, what kind and how large
pub struct ExtraItem { pub item: String, pub kind: &'static str, pub bytes: u64 }

// Define the message record - Purpose: The one shape every reader produces
#[derive(Debug, Default, Clone)]
// Define the structure called Message - Purpose: Everything found in one capture
pub struct Message {
    // Field holding the container kind - Purpose: Shown by describe
    pub container: &'static str,
    // Field holding the tensors - Purpose: Judged against the rules
    pub tensors: Vec<Tensor>,
    // Field holding the metadata - Purpose: Judged against the allow lists
    pub metadata: Vec<Metadata>,
    // Field holding the extras - Purpose: Always violations
    pub extra_items: Vec<ExtraItem>,
}

// Define the reading failures - Purpose: Corrupt is different from too large
#[derive(Debug, PartialEq)]
// Define the enumeration called ReadFailure - Purpose: Why a capture gave no record
pub enum ReadFailure { Unreadable(&'static str), TooLarge(u64) }

// Implement the helpers - Purpose: Shared by all readers
impl Message {
    // Define a function called tensor_message_extra - Purpose: Record one item that is never allowed
    pub fn tensor_message_extra(&mut self, item: impl Into<String>, kind: &'static str, bytes: u64) -> Result<(), ReadFailure> {
        // Conditional block: bound the list - Purpose: A hostile file must not fill memory
        if self.extra_items.len() >= MAXIMUM_TENSORS { return Err(ReadFailure::Unreadable("too many extra items")); }
        // Add the item - Purpose: It becomes a violation
        self.extra_items.push(ExtraItem { item: item.into(), kind, bytes });
        // Return success - Purpose: Continue reading
        Ok(())
    }

    // Define a function called tensor_message_add - Purpose: Record one tensor within the count bound
    pub fn tensor_message_add(&mut self, tensor: Tensor) -> Result<(), ReadFailure> {
        // Conditional block: bound the list - Purpose: A hostile file must not fill memory
        if self.tensors.len() >= MAXIMUM_TENSORS { return Err(ReadFailure::Unreadable("too many tensors")); }
        // Add the tensor - Purpose: It is judged later
        self.tensors.push(tensor);
        // Return success - Purpose: Continue reading
        Ok(())
    }
}

// Define a function called tensor_message_expected_length with a shape and type - Purpose: Bytes the shape calls for, refusing overflow
pub fn tensor_message_expected_length(shape: &[u64], data_type: &str) -> Option<u64> {
    // Multiply with checks - Purpose: A hostile shape must not wrap around
    shape.iter().try_fold(schema_file_element_size(data_type)?, |total, &length| total.checked_mul(length))
}

// Define a function called tensor_message_read with name, bytes, descriptor and limit - Purpose: Choose the reader by the file name ending
pub fn tensor_message_read(name: &str, bytes: &[u8], descriptor: Option<&ProtobufDescriptor>, limit: u64) -> Result<Message, ReadFailure> {
    // Lower the name - Purpose: Endings match regardless of case
    let lower = name.to_ascii_lowercase();
    // Conditional block: safetensors - Purpose: First container
    if lower.ends_with(".safetensors") { return crate::safetensors_reader::safetensors_reader_read(bytes); }
    // Conditional block: npz - Purpose: Second container
    if lower.ends_with(".npz") { return crate::npz_reader::npz_reader_read(bytes, limit); }
    // Conditional block: protobuf - Purpose: Third container needs the descriptor
    if lower.ends_with(".pb") || lower.ends_with(".binpb") || lower.ends_with(".protobuf") {
        // Return the reading - Purpose: Without a descriptor nothing can be checked
        return match descriptor { Some(found) => crate::protobuf_reader::protobuf_reader_read(bytes, found), None => Err(ReadFailure::Unreadable("a protobuf message needs a protobuf_descriptor in the schema")) };
    }
    // Build the refusal record - Purpose: An unsupported kind is content that is not a tensor
    let mut message = Message { container: "unsupported", ..Message::default() };
    // Record it - Purpose: Fail closed
    message.tensor_message_extra("file", "unsupported_file", bytes.len() as u64)?;
    // Return the record - Purpose: The checker reports it
    Ok(message)
}
