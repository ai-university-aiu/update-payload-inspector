// Import the array reader - Purpose: Each member is one array
use crate::npy_reader::npy_reader_read;
// Import the message record - Purpose: The reader's output
use crate::tensor_message::{Message, ReadFailure, Tensor};
// Import the archive reader - Purpose: npz is a zip archive
use crate::zip_reader::zip_reader_read;

// Define a function called npz_reader_read with bytes and a limit - Purpose: Read every member of an npz message
pub fn npz_reader_read(bytes: &[u8], limit: u64) -> Result<Message, ReadFailure> {
    // Read the archive - Purpose: Byte accounting happens there
    let archive = zip_reader_read(bytes, limit)?;
    // Prepare the record - Purpose: Filled below
    let mut message = Message { container: "npz", ..Message::default() };
    // Loop block: record the archive extras - Purpose: Comments, fields and gaps
    for (item, kind, size) in archive.extras { message.tensor_message_extra(item, kind, size)?; }
    // Loop block: for each member, read an array - Purpose: Nothing else belongs
    for member in archive.members {
        // Conditional block: record unused compressed bytes - Purpose: Hidden content
        if member.unused_compressed > 0 { message.tensor_message_extra(member.name.clone(), "unused_compressed_bytes", member.unused_compressed)?; }
        // Conditional block: only array members - Purpose: Other files are not tensors
        let Some(name) = member.name.strip_suffix(".npy") else { message.tensor_message_extra(member.name.clone(), "extra_member", member.content.len() as u64)?; continue };
        // Read the array - Purpose: Header arithmetic
        let array = npy_reader_read(&member.content)?;
        // Conditional block: record long padding - Purpose: Hidden content
        if array.long_padding > 0 { message.tensor_message_extra(name, "header_padding", array.long_padding)?; }
        // Conditional block: record surplus data - Purpose: Hidden content
        if array.surplus_bytes > 0 { message.tensor_message_extra(name, "trailing_bytes", array.surplus_bytes)?; }
        // Conditional block: numeric arrays are tensors - Purpose: Others are violations
        match array.numeric {
            // Arm for numbers - Purpose: Judge as a tensor
            Some((data_type, shape)) => {
                // Compute the size - Purpose: Already checked against the content
                let byte_length = crate::tensor_message::tensor_message_expected_length(&shape, data_type).unwrap_or(u64::MAX);
                // Add the tensor - Purpose: Judged later
                message.tensor_message_add(Tensor { name: name.into(), data_type: data_type.into(), shape, byte_length })?;
            }
            // Arm for objects, text and records - Purpose: Never loaded
            None => message.tensor_message_extra(name, "non_numeric_array", member.content.len() as u64)?,
        }
    }
    // Return the record - Purpose: Ready to judge
    Ok(message)
}
