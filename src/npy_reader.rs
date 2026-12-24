// Import the message record - Purpose: Failures and size arithmetic
use crate::tensor_message::{tensor_message_expected_length, ReadFailure};

// Define the most padding spaces NumPy writes - Purpose: More can carry data
const MAXIMUM_PADDING: usize = 128;

// Define what one array holds - Purpose: A tensor or something else
pub struct Array {
    // Field holding type and shape when the array is numeric - Purpose: None means objects, text or records
    pub numeric: Option<(&'static str, Vec<u64>)>,
    // Field holding surplus data bytes - Purpose: Hidden content
    pub surplus_bytes: u64,
    // Field holding surplus header padding - Purpose: Hidden content
    pub long_padding: u64,
}

// Define a function called npy_reader_type with a type code - Purpose: Translate NumPy codes to schema types
fn npy_reader_type(code: &str) -> Option<&'static str> {
    // Remove the byte order mark - Purpose: Order does not change the type
    let plain = code.strip_prefix(['<', '>', '|', '=']).unwrap_or(code);
    // Conditional block: map each numeric code - Purpose: Everything else is not a tensor
    Some(match plain { "b1" => "BOOL", "u1" => "U8", "i1" => "I8", "u2" => "U16", "i2" => "I16", "u4" => "U32", "i4" => "I32", "u8" => "U64", "i8" => "I64", "f2" => "F16", "f4" => "F32", "f8" => "F64", "c8" => "C64", _ => return None })
}

// Define a function called npy_reader_token with the text and a token - Purpose: Consume one expected piece with at most one following space
fn npy_reader_token<'a>(text: &'a str, token: &str) -> Result<&'a str, ReadFailure> {
    // Strip the token - Purpose: The header has one fixed form
    let rest = text.strip_prefix(token).ok_or(ReadFailure::Unreadable("the array header is not in the NumPy form"))?;
    // Allow one space - Purpose: As NumPy writes it
    Ok(rest.strip_prefix(' ').unwrap_or(rest))
}

// Define a function called npy_reader_shape with the text - Purpose: Read the shape tuple
fn npy_reader_shape(text: &str) -> Result<(Vec<u64>, &str), ReadFailure> {
    // Define the failure - Purpose: One wording
    let bad = ReadFailure::Unreadable("the array shape is invalid");
    // Split at the closing bracket - Purpose: The tuple has no nesting
    let (inner, rest) = text.strip_prefix('(').and_then(|t| t.split_once(')')).ok_or(ReadFailure::Unreadable("the array shape is invalid"))?;
    // Drop the trailing comma of a single item - Purpose: Tuple form
    let inner = inner.strip_suffix(',').unwrap_or(inner);
    // Conditional block: the empty tuple is a single number - Purpose: A scalar
    if inner.is_empty() { return Ok((Vec::new(), rest)); }
    // Parse the numbers - Purpose: Only digits are allowed
    let numbers: Option<Vec<u64>> = inner.split(',').map(|part| part.strip_prefix(' ').unwrap_or(part)).map(|part| part.bytes().all(|b| b.is_ascii_digit()).then(|| part.parse().ok()).flatten()).collect();
    // Return the shape - Purpose: Or the failure
    numbers.map(|list| (list, rest)).ok_or(bad)
}

// Define a function called npy_reader_header with the header text - Purpose: Read exactly the three keys NumPy writes
fn npy_reader_header(text: &str) -> Result<(Option<&'static str>, Vec<u64>, usize), ReadFailure> {
    // Expect the opening and first key - Purpose: Fixed order
    let rest = npy_reader_token(npy_reader_token(text, "{")?, "'descr':")?;
    // Conditional block: a list means records - Purpose: A table is not a tensor
    if rest.starts_with('[') { return Ok((None, Vec::new(), 0)); }
    // Read the quoted code - Purpose: The type
    let (code, rest) = rest.strip_prefix('\'').and_then(|t| t.split_once('\'')).ok_or(ReadFailure::Unreadable("the array type is invalid"))?;
    // Expect the order key - Purpose: Fixed order
    let rest = npy_reader_token(npy_reader_token(rest, ",")?, "'fortran_order':")?;
    // Accept either order - Purpose: It does not change the size
    let rest = rest.strip_prefix("False").or_else(|| rest.strip_prefix("True")).ok_or(ReadFailure::Unreadable("the array order is invalid"))?;
    // Expect the shape key - Purpose: Fixed order
    let rest = npy_reader_token(npy_reader_token(rest, ",")?, "'shape':")?;
    // Read the shape - Purpose: The directions
    let (shape, rest) = npy_reader_shape(rest)?;
    // Accept the closing text - Purpose: Trailing comma as NumPy writes
    let rest = rest.strip_prefix(", }").or_else(|| rest.strip_prefix('}')).ok_or(ReadFailure::Unreadable("the array header has other keys"))?;
    // Take the ending newline off - Purpose: The format requires it
    let padding = rest.strip_suffix('\n').filter(|p| p.bytes().all(|b| b == b' ')).ok_or(ReadFailure::Unreadable("the array header padding is invalid"))?;
    // Return what was read - Purpose: Type, shape and padding length
    Ok((npy_reader_type(code), shape, padding.len()))
}

// Define a function called npy_reader_read with bytes - Purpose: Read one array using lengths only
pub fn npy_reader_read(bytes: &[u8]) -> Result<Array, ReadFailure> {
    // Define the failure - Purpose: Short files
    let short = || ReadFailure::Unreadable("the array is truncated");
    // Conditional block: check the magic - Purpose: Identify the format
    if bytes.get(..6) != Some(&b"\x93NUMPY"[..]) { return Err(ReadFailure::Unreadable("not a NumPy array")); }
    // Read the header length by version - Purpose: Two or four bytes
    let (start, length): (usize, usize) = match bytes.get(6..8) {
        // Arm for version one - Purpose: Two byte length
        Some([1, 0]) => (10, u16::from_le_bytes(bytes.get(8..10).ok_or_else(short)?.try_into().map_err(|_| short())?) as usize),
        // Arm for versions two and three - Purpose: Four byte length
        Some([2 | 3, 0]) => (12, u32::from_le_bytes(bytes.get(8..12).ok_or_else(short)?.try_into().map_err(|_| short())?) as usize),
        // Arm for anything else - Purpose: Unknown version
        _ => return Err(ReadFailure::Unreadable("unknown NumPy array version")),
    };
    // Cut out the header - Purpose: Checked against the real length
    let header = bytes.get(start..start.checked_add(length).ok_or_else(short)?).ok_or_else(short)?;
    // Decode it - Purpose: Text form
    let text = std::str::from_utf8(header).map_err(|_| ReadFailure::Unreadable("the array header is not text"))?;
    // Read the header - Purpose: Type and shape
    let (data_type, shape, padding) = npy_reader_header(text)?;
    // Measure the data - Purpose: What follows the header
    let available = (bytes.len() - start - length) as u64;
    // Compute surplus padding - Purpose: Only the excess counts
    let long_padding = if padding > MAXIMUM_PADDING { padding as u64 } else { 0 };
    // Conditional block: not numeric - Purpose: Objects are never loaded
    let Some(data_type) = data_type else { return Ok(Array { numeric: None, surplus_bytes: 0, long_padding }) };
    // Compute the size the shape needs - Purpose: Refuse overflow
    let needed = tensor_message_expected_length(&shape, data_type).filter(|&n| n <= available).ok_or(ReadFailure::Unreadable("the array shape calls for more bytes than exist"))?;
    // Return the facts - Purpose: Surplus is reported
    Ok(Array { numeric: Some((data_type, shape)), surplus_bytes: available - needed, long_padding })
}
