// Import the failures - Purpose: Unreadable locations
use crate::error_model::ToolError;
// Import the reader trait - Purpose: Bounded reading
use std::io::Read;
// Import the path type - Purpose: Local files
use std::path::Path;

// Define one listed file - Purpose: Short name and full location
pub struct Listed { pub name: String, pub location: String }

// Define the storage door - Purpose: The checker sees only this
pub trait Storage {
    // Declare listing - Purpose: Every file under a location
    fn storage_list(&self, location: &str) -> Result<Vec<Listed>, ToolError>;
    // Declare sizing - Purpose: Ask before reading
    fn storage_size(&self, location: &str) -> Result<u64, ToolError>;
    // Declare reading - Purpose: Never more than the limit
    fn storage_read(&self, location: &str, limit: u64) -> Result<Vec<u8>, ToolError>;
    // Declare writing - Purpose: Reports only
    fn storage_write(&self, location: &str, bytes: &[u8]) -> Result<(), ToolError>;
}

// Define a function called storage_fail with a reason - Purpose: Build the unreadable failure
pub fn storage_fail(reason: impl Into<String>) -> ToolError { ToolError::Unreadable(reason.into()) }

// Define the local adapter - Purpose: Plain files
pub struct LocalStorage;

// Define a function called storage_walk with a folder - Purpose: Collect every entry below it without following links
fn storage_walk(root: &Path, folder: &Path, found: &mut Vec<Listed>, depth: u32) -> Result<(), ToolError> {
    // Conditional block: bound the depth - Purpose: Limit recursion
    if depth > 64 { return Err(storage_fail("the captures folder is nested too deeply")); }
    // Loop block: for each entry - Purpose: Files and folders
    for entry in std::fs::read_dir(folder).map_err(|_| storage_fail("a captures folder could not be listed"))? {
        // Take the entry - Purpose: Errors are unreadable
        let entry = entry.map_err(|_| storage_fail("a captures folder could not be listed"))?;
        // Ask its kind without following links - Purpose: Links are judged, not followed
        let kind = entry.file_type().map_err(|_| storage_fail("a captures entry could not be examined"))?;
        // Conditional block: go into folders - Purpose: Nested captures
        if kind.is_dir() { storage_walk(root, &entry.path(), found, depth + 1)?; continue; }
        // Build the relative name - Purpose: Location independence
        let name = entry.path().strip_prefix(root).unwrap_or(&entry.path()).to_string_lossy().into_owned();
        // Add the file - Purpose: Sizing refuses links and special files
        found.push(Listed { name, location: entry.path().to_str().ok_or_else(|| storage_fail("a file name is not valid text"))?.to_string() });
        // Conditional block: bound the count - Purpose: Limit memory
        if found.len() > crate::checker::MAXIMUM_MESSAGES { return Ok(()); }
    }
    // Return success - Purpose: Folder done
    Ok(())
}

// Implement the door for local files - Purpose: The default build
impl Storage for LocalStorage {
    // Define listing - Purpose: A file lists itself
    fn storage_list(&self, location: &str) -> Result<Vec<Listed>, ToolError> {
        // Examine the location - Purpose: It must exist
        let facts = std::fs::metadata(location).map_err(|_| storage_fail(format!("the location {location} does not exist or cannot be read")))?;
        // Conditional block: a single file - Purpose: Its name is the file name
        if !facts.is_dir() { return Ok(vec![Listed { name: Path::new(location).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), location: location.into() }]); }
        // Walk the folder - Purpose: Every file
        let mut found = Vec::new();
        // Collect - Purpose: Recursive
        storage_walk(Path::new(location), Path::new(location), &mut found, 0)?;
        // Return the list - Purpose: The checker sorts it
        Ok(found)
    }

    // Define sizing - Purpose: Only regular files
    fn storage_size(&self, location: &str) -> Result<u64, ToolError> {
        // Examine without following links - Purpose: A link could point anywhere
        let facts = std::fs::symlink_metadata(location).map_err(|_| storage_fail("the file cannot be examined"))?;
        // Conditional block: refuse links and special files - Purpose: A pipe would never end
        if !facts.is_file() { return Err(storage_fail("not a regular file; links and special files are not followed")); }
        // Return the size - Purpose: Bytes
        Ok(facts.len())
    }

    // Define reading - Purpose: Bounded
    fn storage_read(&self, location: &str, limit: u64) -> Result<Vec<u8>, ToolError> {
        // Conditional block: must be a regular file - Purpose: Opening a pipe would wait forever
        if !std::fs::metadata(location).map_err(|_| storage_fail(format!("the location {location} does not exist or cannot be read")))?.is_file() { return Err(storage_fail(format!("the location {location} is not a regular file"))); }
        // Prepare the buffer - Purpose: Filled below
        let mut bytes = Vec::new();
        // Read one byte past the limit at most - Purpose: Detect growth
        std::fs::File::open(location).and_then(|file| file.take(limit.saturating_add(1)).read_to_end(&mut bytes)).map_err(|_| storage_fail(format!("the location {location} cannot be read")))?;
        // Conditional block: refuse an oversized file - Purpose: Never more than the limit
        if bytes.len() as u64 > limit { return Err(storage_fail(format!("the location {location} is larger than the limit of {limit} bytes"))); }
        // Return the bytes - Purpose: Done
        Ok(bytes)
    }

    // Define writing - Purpose: Reports
    fn storage_write(&self, location: &str, bytes: &[u8]) -> Result<(), ToolError> {
        // Write the file - Purpose: Replace any older report
        std::fs::write(location, bytes).map_err(|_| storage_fail(format!("the report could not be written to {location}")))
    }
}

// Define a function called storage_is_cloud with a location - Purpose: Recognise the three cloud forms
pub fn storage_is_cloud(location: &str) -> bool {
    // Compare the beginnings - Purpose: gs, s3 and abfss
    ["gs://", "s3://", "abfss://"].iter().any(|prefix| location.starts_with(prefix))
}

// Define a function called storage_open with a location - Purpose: Choose the adapter for a location
pub fn storage_open(location: &str) -> Result<Box<dyn Storage>, ToolError> {
    // Conditional block: local paths - Purpose: The default
    if !storage_is_cloud(location) { return Ok(Box::new(LocalStorage)); }
    // Build the cloud adapter - Purpose: Only with the feature
    #[cfg(feature = "cloud_storage")]
    // Return it - Purpose: Real environment credentials
    return Ok(Box::new(crate::cloud_storage::CloudStorage::cloud_storage_new()?));
    // Refuse in the default build - Purpose: Never a silent pass
    #[cfg(not(feature = "cloud_storage"))]
    // Return the refusal - Purpose: Say which feature is missing
    Err(storage_fail("cloud locations need a build with the cloud_storage feature"))
}
