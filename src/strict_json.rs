// Import the serde traits - Purpose: Walk a JSON document without keeping its values
use serde::de::{Deserialize, Deserializer, Error, MapAccess, SeqAccess, Visitor};
// Import the set type - Purpose: Remember the keys of one object
use std::collections::HashSet;
// Import the formatting type - Purpose: Describe what the visitor expects
use std::fmt;

// Define a record called Walk - Purpose: A value that is read and thrown away while objects are checked
struct Walk;

// Implement reading for the walk - Purpose: Let serde drive the walk
impl<'de> Deserialize<'de> for Walk {
    // Define the function - Purpose: Ask for whatever item comes next
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Walk, D::Error> {
        // Walk the item - Purpose: The visitor decides by kind
        deserializer.deserialize_any(Walk)
    }
}

// Implement the visitor - Purpose: Refuse repeated keys and ignore everything else
impl<'de> Visitor<'de> for Walk {
    // Name the produced type - Purpose: Nothing is kept
    type Value = Walk;
    // Define the description - Purpose: Required by serde
    fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result { formatter.write_str("any JSON value") }
    // Define the boolean case - Purpose: Scalars have no keys
    fn visit_bool<E>(self, _value: bool) -> Result<Walk, E> { Ok(Walk) }
    // Define the signed case - Purpose: Scalars have no keys
    fn visit_i64<E>(self, _value: i64) -> Result<Walk, E> { Ok(Walk) }
    // Define the unsigned case - Purpose: Scalars have no keys
    fn visit_u64<E>(self, _value: u64) -> Result<Walk, E> { Ok(Walk) }
    // Define the decimal case - Purpose: Scalars have no keys
    fn visit_f64<E>(self, _value: f64) -> Result<Walk, E> { Ok(Walk) }
    // Define the text case - Purpose: Scalars have no keys
    fn visit_str<E>(self, _value: &str) -> Result<Walk, E> { Ok(Walk) }
    // Define the null case - Purpose: Scalars have no keys
    fn visit_unit<E>(self) -> Result<Walk, E> { Ok(Walk) }

    // Define the list case - Purpose: Objects inside lists follow the same rule
    fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<Walk, A::Error> {
        // Loop block: walk each item - Purpose: Reach every nested object
        while items.next_element::<Walk>()?.is_some() {}
        // Return the walk - Purpose: The list passed
        Ok(Walk)
    }

    // Define the object case - Purpose: This is where repeats are caught
    fn visit_map<A: MapAccess<'de>>(self, mut entries: A) -> Result<Walk, A::Error> {
        // Prepare the key set - Purpose: One set per object
        let mut keys = HashSet::new();
        // Loop block: for each entry, remember its key - Purpose: Find a second use
        while let Some(key) = entries.next_key::<String>()? {
            // Conditional block: refuse a repeat - Purpose: The key text is not echoed
            if !keys.insert(key) { return Err(A::Error::custom("repeated key")); }
            // Walk the value - Purpose: It may hold more objects
            entries.next_value::<Walk>()?;
        }
        // Return the walk - Purpose: The object passed
        Ok(Walk)
    }
}

// Define a function called strict_json_parse with bytes - Purpose: Parse JSON and refuse repeated keys, with a reason that quotes no content
pub fn strict_json_parse(bytes: &[u8]) -> Result<serde_json::Value, String> {
    // Walk the document first - Purpose: A repeated key is a separate reason
    if let Err(error) = serde_json::from_slice::<Walk>(bytes) {
        // Conditional block: name the repeat - Purpose: Say which rule was broken and where
        if error.to_string().starts_with("repeated key") { return Err(format!("a key is repeated at line {} column {}", error.line(), error.column())); }
    }
    // Parse the values - Purpose: Report only the position of a mistake
    serde_json::from_slice(bytes).map_err(|error| format!("not valid JSON at line {} column {}", error.line(), error.column()))
}
