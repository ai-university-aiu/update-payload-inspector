// Import the checker - Purpose: The check command
use crate::checker::checker_run_check;
// Import the failures - Purpose: Exit codes
use crate::error_model::ToolError;
// Import the report writers - Purpose: Output
use crate::report::{report_describe, report_exit_code, report_json, report_text};
// Import the schema loader - Purpose: Both commands
use crate::schema_file::{schema_file_parse, Schema, MAXIMUM_SCHEMA_BYTES};
// Import the storage choice - Purpose: Local or cloud
use crate::storage::storage_open;
// Import the message reader - Purpose: The describe command
use crate::tensor_message::{tensor_message_read, ReadFailure};
// Import the argument parser - Purpose: Command words
use clap::{Parser, Subcommand, ValueEnum};
// Import the writer trait - Purpose: Output streams
use std::io::Write;

// Define the output forms - Purpose: Text or JSON
#[derive(Clone, Copy, ValueEnum)]
// Define the enumeration called Format - Purpose: Chosen with a flag
enum Format { Text, Json }

// Define the program arguments - Purpose: The parser reads this
#[derive(Parser)]
// Describe the program - Purpose: Help text
#[command(name = "update_payload_inspector", version, about = "Check captured federated training messages against a declared tensor schema.")]
// Define the structure called Arguments - Purpose: One command
struct Arguments {
    // Field holding the command - Purpose: check or describe
    #[command(subcommand)]
    // Field holding it - Purpose: Required
    command: Command,
}

// Define the commands - Purpose: The contract
#[derive(Subcommand)]
// Use the specified words - Purpose: check and describe
#[command(rename_all = "snake_case")]
// Define the enumeration called Command - Purpose: Two commands
enum Command {
    // Describe the check command - Purpose: Help text
    #[command(about = "Check every captured message against the schema")]
    // Define the variant called Check - Purpose: Judge the captures
    Check {
        // Field holding the schema location - Purpose: The rules
        #[arg(long, help = "The tensor schema file (local, gs://, s3:// or abfss://)")]
        // Field holding it - Purpose: Required
        schema: String,
        // Field holding the captures location - Purpose: The messages
        #[arg(long, help = "A file or folder of captured messages")]
        // Field holding it - Purpose: Required
        messages: String,
        // Field holding the output form - Purpose: Text by default
        #[arg(long, help = "Report form", value_enum, default_value = "text")]
        // Field holding it - Purpose: Choice
        format: Format,
        // Field holding the report location - Purpose: Optional file
        #[arg(long, help = "Where to write the report; standard output when absent")]
        // Field holding it - Purpose: Standard output when absent
        output: Option<String>,
    },
    // Describe the describe command - Purpose: Help text
    #[command(about = "Show what one message holds, without its values")]
    // Define the variant called Describe - Purpose: Show one message
    Describe {
        // Field holding the message location - Purpose: The capture
        #[arg(long, help = "The captured message to describe")]
        // Field holding it - Purpose: Required
        message: String,
        // Field holding the schema location - Purpose: Needed for protobuf
        #[arg(long, help = "The tensor schema, needed for protobuf messages")]
        // Field holding it - Purpose: Optional
        schema: Option<String>,
        // Field holding the output form - Purpose: Text by default
        #[arg(long, help = "Report form", value_enum, default_value = "text")]
        // Field holding it - Purpose: Choice
        format: Format,
        // Field holding the size limit - Purpose: Bound the read, 256 mebibytes by default
        #[arg(long = "maximum-bytes", help = "Largest message or unpacked content to read", default_value_t = 268_435_456, value_parser = clap::value_parser!(u64).range(1..=1_073_741_824))]
        // Field holding it - Purpose: Bytes
        maximum_bytes: u64,
    },
}

// Define a function called command_line_schema with a location - Purpose: Load a schema from any location
fn command_line_schema(location: &str) -> Result<Schema, ToolError> {
    // Open the adapter - Purpose: Local or cloud
    let storage = storage_open(location)?;
    // Read within the schema bound - Purpose: Check before parsing
    schema_file_parse(&storage.storage_read(location, MAXIMUM_SCHEMA_BYTES)?)
}

// Define a function called command_line_execute with a command - Purpose: Run it and say what to print
fn command_line_execute(command: Command, output_stream: &mut dyn Write) -> Result<i32, ToolError> {
    // Define the print failure - Purpose: A closed output is an unreadable location
    let closed = |_| ToolError::Unreadable("the output could not be written".into());
    // Conditional block: choose the command - Purpose: Two commands
    match command {
        // Arm for check - Purpose: Judge the captures
        Command::Check { schema, messages, format, output } => {
            // Load the schema - Purpose: Rules first
            let schema = command_line_schema(&schema)?;
            // Run the check - Purpose: Through the storage door
            let report = checker_run_check(storage_open(&messages)?.as_ref(), &schema, &messages)?;
            // Write the report in the chosen form - Purpose: Same facts
            let text = match format { Format::Json => report_json(&report), Format::Text => report_text(&report) };
            // Conditional block: file or standard output - Purpose: As asked
            match output { Some(location) => storage_open(&location)?.storage_write(&location, text.as_bytes())?, None => output_stream.write_all(text.as_bytes()).map_err(closed)? }
            // Return the code - Purpose: The verdict
            Ok(report_exit_code(&report))
        }
        // Arm for describe - Purpose: Show one message
        Command::Describe { message, schema, format, maximum_bytes } => {
            // Load the schema when given - Purpose: For the descriptor
            let schema = schema.map(|location| command_line_schema(&location)).transpose()?;
            // Take the descriptor - Purpose: Protobuf only
            let descriptor = schema.as_ref().and_then(|s| s.protobuf_descriptor.as_ref());
            // Find whether it is protobuf - Purpose: Say plainly what is missing
            let protobuf = [".pb", ".binpb", ".protobuf"].iter().any(|ending| message.to_ascii_lowercase().ends_with(ending));
            // Conditional block: protobuf without a descriptor - Purpose: A configuration mistake
            if protobuf && descriptor.is_none() { return Err(ToolError::Configuration("a protobuf message needs --schema with a protobuf_descriptor".into())); }
            // Read within the limit - Purpose: Never more
            let bytes = storage_open(&message)?.storage_read(&message, maximum_bytes)?;
            // Read the message - Purpose: Facts only
            let found = tensor_message_read(&message, &bytes, descriptor, maximum_bytes).map_err(|failure| ToolError::Unreadable(match failure { ReadFailure::Unreadable(reason) => reason.to_string(), ReadFailure::TooLarge(total) => format!("the unpacked content of {total} bytes passes the limit") }))?;
            // Print it - Purpose: Chosen form
            output_stream.write_all(report_describe(&found, matches!(format, Format::Json)).as_bytes()).map_err(closed)?;
            // Return success - Purpose: Describe judges nothing
            Ok(0)
        }
    }
}

// Define a function called command_line_run with arguments and streams - Purpose: The whole program
pub fn command_line_run(arguments: Vec<std::ffi::OsString>, output: &mut dyn Write, errors: &mut dyn Write) -> i32 {
    // Parse the words - Purpose: Mistakes are configuration errors
    let parsed = match Arguments::try_parse_from(arguments) {
        // Arm for good words - Purpose: Continue
        Ok(parsed) => parsed,
        // Arm for help, version and mistakes - Purpose: Help is success
        Err(error) => {
            // Define the message - Purpose: Printed to one of two streams
            let text = error.to_string();
            // Print to the right stream - Purpose: Help to output, mistakes to errors; a failure to print changes nothing
            let _ = if error.use_stderr() { errors.write_all(text.as_bytes()) } else { output.write_all(text.as_bytes()) };
            // Return the code - Purpose: Zero or two
            return if error.use_stderr() { 2 } else { 0 };
        }
    };
    // Run the command catching faults - Purpose: An internal fault is exit code four
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| command_line_execute(parsed.command, output))).unwrap_or_else(|_| Err(ToolError::Internal("an internal error stopped the run".into())));
    // Conditional block: report failures - Purpose: One line to the error stream
    result.unwrap_or_else(|error| {
        // Print the reason - Purpose: Say what went wrong
        let _ = writeln!(errors, "error: {}", error.error_model_reason());
        // Return the code - Purpose: The documented one
        error.error_model_exit_code()
    })
}
