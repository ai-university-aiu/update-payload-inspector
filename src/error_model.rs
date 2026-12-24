// Define the failure kinds - Purpose: Each kind has one exit code
#[derive(Debug, Clone, PartialEq, Eq)]
// Define the enumeration called ToolError - Purpose: Every failure that stops a run
pub enum ToolError {
    // Variant for a bad configuration or schema - Purpose: Exit code two
    Configuration(String),
    // Variant for an unreadable input or location - Purpose: Exit code three
    Unreadable(String),
    // Variant for a fault inside the tool - Purpose: Exit code four
    Internal(String),
}

// Implement the helpers - Purpose: Map failures to codes and words
impl ToolError {
    // Define a function called error_model_exit_code - Purpose: The documented code of this failure
    pub fn error_model_exit_code(&self) -> i32 {
        // Conditional block: choose by kind - Purpose: One code each
        match self { ToolError::Configuration(_) => 2, ToolError::Unreadable(_) => 3, ToolError::Internal(_) => 4 }
    }

    // Define a function called error_model_reason - Purpose: The words shown to the user
    pub fn error_model_reason(&self) -> &str {
        // Conditional block: take the text of any kind - Purpose: All kinds carry one
        match self { ToolError::Configuration(text) | ToolError::Unreadable(text) | ToolError::Internal(text) => text }
    }
}
