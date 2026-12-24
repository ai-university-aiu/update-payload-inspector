// Import the failures - Purpose: Every cloud problem is an unreadable location
use crate::error_model::ToolError;
// Import the storage door - Purpose: The adapter implements it
use crate::storage::{storage_fail, storage_is_cloud, Listed, LocalStorage, Storage};
// Import the stream helper - Purpose: Read listings one by one
use futures::StreamExt;
// Import the store interface - Purpose: One open source interface for all three platforms
use object_store::{path::Path as ObjectPath, ObjectStore, ObjectStoreExt};
// Import shared pointers - Purpose: Stores are shared
use std::sync::Arc;

// Define the store factory - Purpose: Given scheme, container and account, give a store; tests replace it
pub type StoreFactory = Box<dyn Fn(&str, &str, &str) -> Result<Arc<dyn ObjectStore>, ToolError>>;

// Define the parsed address - Purpose: The parts of a cloud location
struct Address { base: String, scheme: &'static str, container: String, account: String, path: String }

// Define a function called cloud_storage_parse with a location - Purpose: Split an address strictly
fn cloud_storage_parse(location: &str) -> Result<Address, ToolError> {
    // Define the refusal - Purpose: One wording
    let bad = || storage_fail(format!("the location {location} is not a valid cloud address"));
    // Find the scheme - Purpose: Three forms
    let scheme = ["gs://", "s3://", "abfss://"].into_iter().find(|s| location.starts_with(s)).ok_or_else(bad)?;
    // Split authority and path - Purpose: Container then object
    let (authority, path) = location[scheme.len()..].split_once('/').unwrap_or((&location[scheme.len()..], ""));
    // Conditional block: Azure may name the account - Purpose: Only the storage host is accepted
    let (container, account) = match authority.split_once('@') {
        // Arm for a named account - Purpose: Account then fixed host
        Some((name, host)) if scheme == "abfss://" => (name, host.strip_suffix(".dfs.core.windows.net").filter(|a| !a.is_empty() && !a.contains(['.', '@'])).ok_or_else(bad)?),
        // Arm for an at sign elsewhere - Purpose: Refuse
        Some(_) => return Err(bad()),
        // Arm for a plain container - Purpose: No account
        None => (authority, ""),
    };
    // Remove a trailing slash - Purpose: Folder form
    let path = path.trim_end_matches('/');
    // Conditional block: refuse empty names and dotted pieces - Purpose: No climbing
    if container.is_empty() || container.contains([':', '\\']) || (!path.is_empty() && path.split('/').any(|p| p.is_empty() || p == "." || p == "..")) { return Err(bad()); }
    // Return the parts - Purpose: Done
    Ok(Address { base: format!("{scheme}{authority}"), scheme, container: container.into(), account: account.into(), path: path.into() })
}

// Define a function called cloud_storage_reason with a store error - Purpose: A plain reason that copies no address or token from the error
fn cloud_storage_reason(error: &object_store::Error) -> &'static str {
    // Conditional block: by kind - Purpose: Three reasons suffice
    match error {
        // Arm for missing objects - Purpose: Common case
        object_store::Error::NotFound { .. } => "the object was not found",
        // Arm for refused access - Purpose: Credentials
        object_store::Error::PermissionDenied { .. } | object_store::Error::Unauthenticated { .. } => "access was denied or credentials are missing",
        // Arm for the rest - Purpose: Unreachable or refused
        _ => "the store could not be reached or refused the request",
    }
}

// Define a function called cloud_storage_environment_store - Purpose: Real stores from each platform's standard settings
fn cloud_storage_environment_store(scheme: &str, container: &str, account: &str) -> Result<Arc<dyn ObjectStore>, ToolError> {
    // Define the failure - Purpose: Say which container, never the settings
    let fail = |_| storage_fail(format!("the store for {scheme}{container} could not be set up; check the standard credential settings"));
    // Conditional block: choose the platform - Purpose: One builder each
    let store: Arc<dyn ObjectStore> = match scheme {
        // Arm for Amazon - Purpose: Standard AWS variables
        "s3://" => Arc::new(object_store::aws::AmazonS3Builder::from_env().with_bucket_name(container).build().map_err(fail)?),
        // Arm for Azure - Purpose: Standard Azure variables
        "abfss://" => {
            // Start the builder - Purpose: Environment first
            let builder = object_store::azure::MicrosoftAzureBuilder::from_env().with_container_name(container);
            // Add the account when named - Purpose: From the address
            let builder = if account.is_empty() { builder } else { builder.with_account(account) };
            // Build the store - Purpose: Done
            Arc::new(builder.build().map_err(fail)?)
        }
        // Arm for Google - Purpose: Standard variables and the emulator convention
        _ => {
            // Start the builder - Purpose: Environment first
            let mut builder = object_store::gcp::GoogleCloudStorageBuilder::from_env().with_bucket_name(container);
            // Conditional block: the emulator variable - Purpose: No credentials are sent to an emulator
            if let Some(host) = std::env::var("STORAGE_EMULATOR_HOST").ok().filter(|h| !h.trim().is_empty()) {
                // Complete the address - Purpose: Plain HTTP unless a scheme is given
                let base = if host.contains("://") { host } else { format!("http://{host}") };
                // Make a placeholder token - Purpose: The library wants one
                let placeholder: object_store::gcp::GcpCredentialProvider = Arc::new(object_store::StaticCredentialProvider::new(object_store::gcp::GcpCredential { bearer: "local-emulator".into() }));
                // Point at the emulator - Purpose: Unsigned requests
                builder = builder.with_base_url(&base).with_client_options(object_store::ClientOptions::new().with_allow_http(true)).with_skip_signature(true).with_credentials(placeholder);
            }
            // Build the store - Purpose: Done
            Arc::new(builder.build().map_err(fail)?)
        }
    };
    // Return the store - Purpose: Done
    Ok(store)
}

// Define the adapter - Purpose: A store factory and a small runtime
pub struct CloudStorage { factory: StoreFactory, runtime: tokio::runtime::Runtime }

// Implement the helpers - Purpose: Construction and opening
impl CloudStorage {
    // Define a function called cloud_storage_new - Purpose: The adapter over real settings
    pub fn cloud_storage_new() -> Result<CloudStorage, ToolError> { CloudStorage::cloud_storage_with_factory(Box::new(cloud_storage_environment_store)) }

    // Define a function called cloud_storage_with_factory - Purpose: The seam for tests
    pub fn cloud_storage_with_factory(factory: StoreFactory) -> Result<CloudStorage, ToolError> {
        // Build a one thread runtime - Purpose: Make the calls wait
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|_| ToolError::Internal("the cloud runtime could not start".into()))?;
        // Return the adapter - Purpose: Done
        Ok(CloudStorage { factory, runtime })
    }

    // Define a function called cloud_storage_open with a location - Purpose: Parse, open and name the object
    fn cloud_storage_open(&self, location: &str) -> Result<(Address, Arc<dyn ObjectStore>, ObjectPath), ToolError> {
        // Parse the address - Purpose: Strict
        let address = cloud_storage_parse(location)?;
        // Open the store - Purpose: Through the factory
        let store = (self.factory)(address.scheme, &address.container, &address.account)?;
        // Convert the path - Purpose: The store checks characters
        let path = ObjectPath::parse(&address.path).map_err(|_| storage_fail(format!("the location {location} has a path the store cannot accept")))?;
        // Return the parts - Purpose: Done
        Ok((address, store, path))
    }

    // Define a function called cloud_storage_fail - Purpose: Name the location and the safe reason
    fn cloud_storage_fail(location: &str, error: &object_store::Error) -> ToolError { storage_fail(format!("{location}: {}", cloud_storage_reason(error))) }
}

// Implement the storage door - Purpose: Local paths go to the local adapter
impl Storage for CloudStorage {
    // Define listing - Purpose: One object or every object under a folder
    fn storage_list(&self, location: &str) -> Result<Vec<Listed>, ToolError> {
        // Conditional block: local paths - Purpose: Unchanged behavior
        if !storage_is_cloud(location) { return LocalStorage.storage_list(location); }
        // Open the store - Purpose: And parse
        let (address, store, path) = self.cloud_storage_open(location)?;
        // Run the calls - Purpose: Wait for the answers
        self.runtime.block_on(async {
            // Conditional block: the location may be one object - Purpose: File form
            if !address.path.is_empty() && store.head(&path).await.is_ok() {
                // Return just it - Purpose: Named by its last piece
                return Ok(vec![Listed { name: path.filename().unwrap_or_default().to_string(), location: location.into() }]);
            }
            // Start the listing - Purpose: Everything under the folder
            let mut stream = store.list(Some(&path));
            // Prepare the list - Purpose: Filled below
            let mut found = Vec::new();
            // Loop block: for each object, keep its names - Purpose: Stop just past the bound
            while let Some(item) = stream.next().await {
                // Take the object - Purpose: Errors stop the run
                let meta = item.map_err(|e| CloudStorage::cloud_storage_fail(location, &e))?;
                // Build the key - Purpose: As the store gives it
                let key = meta.location.as_ref().to_string();
                // Make the relative name - Purpose: Location independence
                let name = key.strip_prefix(&address.path).unwrap_or(&key).trim_start_matches('/').to_string();
                // Add it - Purpose: Full address for reading
                found.push(Listed { name, location: format!("{}/{key}", address.base) });
                // Conditional block: bound the count - Purpose: Limit memory
                if found.len() > crate::checker::MAXIMUM_MESSAGES { break; }
            }
            // Return the list - Purpose: The checker sorts it
            Ok(found)
        })
    }

    // Define sizing - Purpose: Ask the store
    fn storage_size(&self, location: &str) -> Result<u64, ToolError> {
        // Conditional block: local paths - Purpose: Unchanged behavior
        if !storage_is_cloud(location) { return LocalStorage.storage_size(location); }
        // Open the store - Purpose: And parse
        let (_, store, path) = self.cloud_storage_open(location)?;
        // Return the size - Purpose: From the object's facts
        self.runtime.block_on(store.head(&path)).map(|meta| meta.size).map_err(|e| CloudStorage::cloud_storage_fail(location, &e))
    }

    // Define reading - Purpose: Bounded while streaming
    fn storage_read(&self, location: &str, limit: u64) -> Result<Vec<u8>, ToolError> {
        // Conditional block: local paths - Purpose: Unchanged behavior
        if !storage_is_cloud(location) { return LocalStorage.storage_read(location, limit); }
        // Open the store - Purpose: And parse
        let (_, store, path) = self.cloud_storage_open(location)?;
        // Run the calls - Purpose: Wait for the answers
        self.runtime.block_on(async {
            // Start the download - Purpose: As a stream
            let mut stream = store.get(&path).await.map_err(|e| CloudStorage::cloud_storage_fail(location, &e))?.into_stream();
            // Prepare the buffer - Purpose: Filled below
            let mut bytes = Vec::new();
            // Loop block: for each piece, append within the limit - Purpose: Never hold more
            while let Some(piece) = stream.next().await {
                // Take the piece - Purpose: Errors stop the run
                let piece = piece.map_err(|e| CloudStorage::cloud_storage_fail(location, &e))?;
                // Conditional block: refuse an oversized object - Purpose: Bounded memory
                if bytes.len() as u64 + piece.len() as u64 > limit { return Err(storage_fail(format!("the location {location} is larger than the limit of {limit} bytes"))); }
                // Append it - Purpose: Keep the bytes
                bytes.extend_from_slice(&piece);
            }
            // Return the bytes - Purpose: Done
            Ok(bytes)
        })
    }

    // Define writing - Purpose: Reports
    fn storage_write(&self, location: &str, bytes: &[u8]) -> Result<(), ToolError> {
        // Conditional block: local paths - Purpose: Unchanged behavior
        if !storage_is_cloud(location) { return LocalStorage.storage_write(location, bytes); }
        // Open the store - Purpose: And parse
        let (_, store, path) = self.cloud_storage_open(location)?;
        // Put the object - Purpose: One write
        self.runtime.block_on(store.put(&path, bytes.to_vec().into())).map(|_| ()).map_err(|e| CloudStorage::cloud_storage_fail(location, &e))
    }
}
