// Import the report - Purpose: What is written
use crate::checker::{checker_short_name, Report};
// Import the message record - Purpose: Describe output
use crate::tensor_message::Message;

// Define a function called report_exit_code with a report - Purpose: The documented code of a verdict
pub fn report_exit_code(report: &Report) -> i32 {
    // Conditional block: by verdict - Purpose: Pass, finding, unreadable
    match report.verdict { "pass" => 0, "fail" => 1, _ => 3 }
}

// Define a function called report_json with a value - Purpose: Stable indented JSON
pub fn report_json<T: serde::Serialize>(value: &T) -> String {
    // Write it - Purpose: End with a newline
    serde_json::to_string_pretty(value).unwrap_or_default() + "\n"
}

// Define a function called report_text with a report - Purpose: The same facts for a person
pub fn report_text(report: &Report) -> String {
    // Start with the verdict - Purpose: Most important first
    let mut lines = vec![format!("verdict: {}", report.verdict), format!("messages checked: {}", report.messages_checked)];
    // Add each violation - Purpose: One line each
    lines.extend(report.violations.iter().map(|v| format!("violation: {} | {} | {} | {}", v.message, v.rule, v.item, v.detail)));
    // Conditional block: say what was left out - Purpose: Never cut silently
    if report.violations_omitted > 0 { lines.push(format!("violations not listed: {}", report.violations_omitted)); }
    // Add each unreadable message - Purpose: One line each
    lines.extend(report.unreadable.iter().map(|u| format!("unreadable: {} | {}", u.message, u.reason)));
    // Add each loose rule - Purpose: Show the weak places
    lines.extend(report.loose_rules.iter().map(|rule| format!("loose rule: {}", checker_short_name(rule))));
    // Add the limit - Purpose: Every report states it
    lines.push(format!("limitation: {}", report.limitation));
    // Join the lines - Purpose: End with a newline
    lines.join("\n") + "\n"
}

// Define a function called report_describe with a message and a format flag - Purpose: Show what one message holds, never its values
pub fn report_describe(message: &Message, as_json: bool) -> String {
    // Build the facts - Purpose: One structure for both forms
    let tensors: Vec<_> = message.tensors.iter().map(|t| serde_json::json!({"name": checker_short_name(&t.name), "data_type": t.data_type, "shape": t.shape, "byte_length": t.byte_length})).collect();
    // Gather metadata - Purpose: Keys and lengths
    let metadata: Vec<_> = message.metadata.iter().map(|m| serde_json::json!({"key": checker_short_name(&m.key), "bytes": m.bytes})).collect();
    // Gather extras - Purpose: Items, kinds and sizes
    let extras: Vec<_> = message.extra_items.iter().map(|e| serde_json::json!({"item": checker_short_name(&e.item), "kind": e.kind, "bytes": e.bytes})).collect();
    // Conditional block: JSON form - Purpose: For programs
    if as_json { return report_json(&serde_json::json!({"container": message.container, "tensors": tensors, "metadata": metadata, "extra_items": extras})); }
    // Start the text - Purpose: For a person
    let mut text = format!("container: {}\n", message.container);
    // Loop block: one line per item - Purpose: Same facts
    for (label, list) in [("tensor", tensors), ("metadata", metadata), ("extra item", extras)] {
        // Add the lines - Purpose: Compact JSON per item
        for item in list { text.push_str(&format!("{label}: {item}\n")); }
    }
    // Return the text - Purpose: Done
    text
}
