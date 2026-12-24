// Import the failures - Purpose: Corrupt and too large
use crate::tensor_message::ReadFailure;
// Import the inflater - Purpose: Unpack deflate members with a hard stop
use flate2::{Decompress, FlushDecompress, Status};

// Define one archive member - Purpose: Its name and unpacked bytes
pub struct Member { pub name: String, pub content: Vec<u8>, pub unused_compressed: u64 }

// Define the whole archive reading - Purpose: Members and everything else
pub struct Archive {
    // Field holding the members - Purpose: In directory order
    pub members: Vec<Member>,
    // Field holding extras as name, kind and size - Purpose: Content no member explains
    pub extras: Vec<(String, &'static str, u64)>,
}

// Define one central directory entry - Purpose: What the directory claims
struct Entry { name: String, method: u16, crc: u32, packed: u64, size: u64, offset: u64 }

// Define the failure for damage - Purpose: One wording
const DAMAGED: ReadFailure = ReadFailure::Unreadable("the archive is damaged or uses an unsupported zip feature");

// Define a function called zip_reader_slice with bytes, start and length - Purpose: A checked piece of the file
fn zip_reader_slice(bytes: &[u8], start: u64, length: u64) -> Result<&[u8], ReadFailure> {
    // Compute the end with checks - Purpose: No overflow and no passing the end
    let end = start.checked_add(length).filter(|&e| e <= bytes.len() as u64).ok_or(DAMAGED)?;
    // Return the piece - Purpose: Safe after the check
    Ok(&bytes[start as usize..end as usize])
}

// Define a function called zip_reader_number with a piece, position and width - Purpose: Read a little endian number
fn zip_reader_number(piece: &[u8], at: usize, width: usize) -> u64 {
    // Fold the bytes from the top - Purpose: Little endian
    piece[at..at + width].iter().rev().fold(0, |total, &byte| total << 8 | byte as u64)
}

// Define a function called zip_reader_directory with bytes - Purpose: Find the end record and read every central entry
fn zip_reader_directory(bytes: &[u8], extras: &mut Vec<(String, &'static str, u64)>) -> Result<(Vec<Entry>, u64, u64), ReadFailure> {
    // Search backwards for the end record - Purpose: A comment may follow it
    let end = (0..=bytes.len().checked_sub(22).ok_or(DAMAGED)?).rev().take(65_536).find(|&at| bytes[at..].starts_with(b"PK\x05\x06")).ok_or(DAMAGED)?;
    // Read the record - Purpose: Counts and place of the directory
    let record = &bytes[end..end + 22];
    // Take the numbers - Purpose: Entry count, size and start
    let (count, size, start) = (zip_reader_number(record, 10, 2), zip_reader_number(record, 12, 4), zip_reader_number(record, 16, 4));
    // Conditional block: the directory must sit right before the end record - Purpose: No room for surprises and no multiple disks
    if start.checked_add(size) != Some(end as u64) || zip_reader_number(record, 4, 4) != 0 || zip_reader_number(record, 8, 2) != count { return Err(DAMAGED); }
    // Measure the comment - Purpose: Everything after the record
    let comment = (bytes.len() - end - 22) as u64;
    // Conditional block: record a comment or trailing bytes - Purpose: Hidden content
    if comment > 0 { extras.push(("archive".into(), "archive_comment", comment)); }
    // Prepare the walk - Purpose: One entry after another
    let (mut entries, mut at, mut names) = (Vec::new(), start, std::collections::BTreeSet::new());
    // Loop block: for each entry, read it - Purpose: Strict fields
    for _ in 0..count {
        // Read the fixed part - Purpose: Forty six bytes
        let fixed = zip_reader_slice(bytes, at, 46)?;
        // Take the lengths - Purpose: Name, extra and comment
        let (name_length, extra_length, comment_length) = (zip_reader_number(fixed, 28, 2), zip_reader_number(fixed, 30, 2), zip_reader_number(fixed, 32, 2));
        // Conditional block: refuse bad signature, encryption and streaming - Purpose: Sizes must be known
        if !fixed.starts_with(b"PK\x01\x02") || zip_reader_number(fixed, 8, 2) & 0x0009 != 0 { return Err(DAMAGED); }
        // Read the name - Purpose: Text only
        let name = std::str::from_utf8(zip_reader_slice(bytes, at + 46, name_length)?).map_err(|_| DAMAGED)?.to_string();
        // Conditional block: repeated names are refused - Purpose: One name must not hide another
        if !names.insert(name.clone()) { return Err(ReadFailure::Unreadable("the archive repeats a member name")); }
        // Conditional block: record central extra fields and comments - Purpose: NumPy writes neither
        if extra_length + comment_length > 0 { extras.push((name.clone(), "extra_field", extra_length + comment_length)); }
        // Keep the entry - Purpose: Read its data next
        entries.push(Entry { name, method: zip_reader_number(fixed, 10, 2) as u16, crc: zip_reader_number(fixed, 16, 4) as u32, packed: zip_reader_number(fixed, 20, 4), size: zip_reader_number(fixed, 24, 4), offset: zip_reader_number(fixed, 42, 4) });
        // Advance - Purpose: Next entry
        at += 46 + name_length + extra_length + comment_length;
    }
    // Conditional block: the entries must fill the directory - Purpose: No unexplained bytes
    if at != end as u64 { return Err(DAMAGED); }
    // Return entries and the covered range - Purpose: For the gap check
    Ok((entries, start, bytes.len() as u64))
}

// Define a function called zip_reader_local with bytes and an entry - Purpose: Check the local header against the directory and find the data
fn zip_reader_local(bytes: &[u8], entry: &Entry, extras: &mut Vec<(String, &'static str, u64)>) -> Result<(u64, u64), ReadFailure> {
    // Read the fixed part - Purpose: Thirty bytes
    let fixed = zip_reader_slice(bytes, entry.offset, 30)?;
    // Take the lengths - Purpose: Name and extra
    let (name_length, extra_length) = (zip_reader_number(fixed, 26, 2), zip_reader_number(fixed, 28, 2));
    // Read name and extra - Purpose: Compare and inspect
    let (name, mut extra) = (zip_reader_slice(bytes, entry.offset + 30, name_length)?, zip_reader_slice(bytes, entry.offset + 30 + name_length, extra_length)?);
    // Take the sizes - Purpose: Unpacked then packed, as the large form orders them
    let (mut size, mut packed) = (zip_reader_number(fixed, 22, 4), zip_reader_number(fixed, 18, 4));
    // Loop block: for each extra field, accept only the large size field - Purpose: NumPy writes that one
    while !extra.is_empty() {
        // Conditional block: a field needs four bytes of heading - Purpose: Short tails are extras
        if extra.len() < 4 { extras.push((entry.name.clone(), "extra_field", extra.len() as u64)); break; }
        // Read identifier and length - Purpose: Walk the fields
        let (identifier, length) = (zip_reader_number(extra, 0, 2), zip_reader_number(extra, 2, 2) as usize);
        // Take the body - Purpose: Checked length
        let body = extra.get(4..4 + length).ok_or(DAMAGED)?;
        // Conditional block: the large size field - Purpose: It replaces both sizes
        if identifier == 1 && length == 16 && size == 0xFFFF_FFFF && packed == 0xFFFF_FFFF { size = zip_reader_number(body, 0, 8); packed = zip_reader_number(body, 8, 8); }
        // Otherwise record it - Purpose: Unknown fields can carry data
        else { extras.push((entry.name.clone(), "extra_field", length as u64 + 4)); }
        // Advance - Purpose: Next field
        extra = &extra[4 + length..];
    }
    // Conditional block: both records must agree - Purpose: Two stories mean tampering
    if !fixed.starts_with(b"PK\x03\x04") || zip_reader_number(fixed, 14, 4) != u64::from(entry.crc) || name != entry.name.as_bytes() || zip_reader_number(fixed, 8, 2) != entry.method as u64 || zip_reader_number(fixed, 6, 2) & 0x0009 != 0 || size != entry.size || packed != entry.packed { return Err(DAMAGED); }
    // Return where the data starts and ends - Purpose: For unpacking and coverage
    Ok((entry.offset + 30 + name_length + extra_length, entry.offset + 30 + name_length + extra_length + packed))
}

// Define a function called zip_reader_unpack with packed bytes and an entry - Purpose: Unpack with a hard stop at the claimed size
fn zip_reader_unpack(packed: &[u8], entry: &Entry) -> Result<(Vec<u8>, u64), ReadFailure> {
    // Conditional block: choose by method - Purpose: Only stored and deflate
    let (content, unused) = match entry.method {
        // Arm for stored - Purpose: Sizes must be equal
        0 if entry.packed == entry.size => (packed.to_vec(), 0),
        // Arm for deflate - Purpose: One extra byte of room shows an overrun
        8 => {
            // Prepare the inflater and buffer - Purpose: The size was already bounded
            let (mut inflater, mut content) = (Decompress::new(false), Vec::with_capacity(entry.size as usize + 1));
            // Unpack in one call - Purpose: The buffer cannot grow
            let status = inflater.decompress_vec(packed, &mut content, FlushDecompress::Finish).map_err(|_| DAMAGED)?;
            // Conditional block: the stream must end - Purpose: Otherwise it is longer or broken
            if status != Status::StreamEnd { return Err(DAMAGED); }
            // Return content and unused bytes - Purpose: Bytes after the stream are hidden content
            (content, packed.len() as u64 - inflater.total_in())
        }
        // Arm for anything else - Purpose: Unsupported
        _ => return Err(DAMAGED),
    };
    // Conditional block: size and checksum must match - Purpose: Detect damage
    if content.len() as u64 != entry.size || crc32fast::hash(&content) != entry.crc { return Err(DAMAGED); }
    // Return the content - Purpose: Ready to read
    Ok((content, unused))
}

// Define a function called zip_reader_read with bytes and a limit - Purpose: Read the archive and account for every byte
pub fn zip_reader_read(bytes: &[u8], limit: u64) -> Result<Archive, ReadFailure> {
    // Prepare the extras - Purpose: Filled along the way
    let mut extras = Vec::new();
    // Read the directory - Purpose: What the archive claims
    let (entries, directory_start, file_end) = zip_reader_directory(bytes, &mut extras)?;
    // Add the claimed sizes - Purpose: Before any unpacking
    let total = entries.iter().fold(0u64, |sum, entry| sum.saturating_add(entry.size));
    // Conditional block: refuse a bomb - Purpose: The limit comes first
    if total > limit { return Err(ReadFailure::TooLarge(total)); }
    // Prepare the results - Purpose: Members and covered ranges
    let (mut members, mut ranges) = (Vec::new(), vec![(directory_start, file_end)]);
    // Loop block: for each entry, check and collect its range - Purpose: Overlap must be refused before unpacking
    for entry in &entries {
        // Find the data - Purpose: Local header check
        let (data_start, data_end) = zip_reader_local(bytes, entry, &mut extras)?;
        // Conditional block: data must end before the directory - Purpose: Layout rule
        if data_end > directory_start { return Err(DAMAGED); }
        // Keep the range - Purpose: Coverage
        ranges.push((entry.offset, data_end));
        // Remember the data start - Purpose: Unpack after the overlap check
        members.push((data_start, data_end));
    }
    // Order the ranges - Purpose: Find gaps and overlaps
    ranges.sort_unstable();
    // Track the covered end - Purpose: Start of the file
    let mut covered = 0;
    // Loop block: for each range, compare - Purpose: Gaps hide bytes
    for (start, stop) in ranges {
        // Conditional block: refuse overlap - Purpose: Overlapping members are a known attack
        if start < covered { return Err(DAMAGED); }
        // Conditional block: record a gap - Purpose: Bytes nothing explains
        if start > covered { extras.push((format!("archive byte {covered}"), "uncovered_bytes", start - covered)); }
        // Advance - Purpose: Next range
        covered = stop;
    }
    // Unpack each member - Purpose: Sizes are bounded and ranges do not overlap
    let members = entries.iter().zip(members).map(|(entry, (start, stop))| zip_reader_unpack(&bytes[start as usize..stop as usize], entry).map(|(content, unused_compressed)| Member { name: entry.name.clone(), content, unused_compressed })).collect::<Result<Vec<_>, _>>()?;
    // Return the archive - Purpose: Ready for the npz reader
    Ok(Archive { members, extras })
}
