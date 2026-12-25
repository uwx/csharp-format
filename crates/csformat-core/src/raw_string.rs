//! Indentation shared by the formatter and the raw-literal value comparison.

use crate::lexer::interpolations;

/// Replace only the closing delimiter's exact whitespace prefix on literal lines.
/// A line that starts in an interpolation belongs to the embedded C# expression.
pub(crate) fn with_indent(text: &str, indent: &str) -> Option<String> {
    let first_end = text.find(['\r', '\n'])?;
    let delimiter = text[..first_end].trim_end_matches([' ', '\t']);
    let quotes = delimiter.trim_start_matches('$');
    if quotes.len() < 3 || !quotes.bytes().all(|b| b == b'"') {
        return None;
    }
    let body_start = first_end
        + if text[first_end..].starts_with("\r\n") {
            2
        } else {
            1
        };
    let last_start = text.rfind(['\r', '\n'])? + 1;
    let last = &text[last_start..];
    let closing = last.trim_start_matches([' ', '\t']);
    if closing
        .strip_suffix("u8")
        .or_else(|| closing.strip_suffix("U8"))
        .unwrap_or(closing)
        != quotes
    {
        return None;
    }
    let margin = &last[..last.len() - closing.len()];
    let ranges = interpolations(text)?;
    let mut holes = ranges.iter().peekable();
    let mut out = String::from(&text[..body_start]);
    let mut start = body_start;
    while start < last_start {
        let end = start + text[start..last_start].find(['\r', '\n'])?;
        let line = &text[start..end];
        while holes.next_if(|hole| hole.full.end <= start).is_some() {}
        if holes.peek().is_some_and(|hole| hole.full.start < start) {
            out.push_str(line);
        } else if let Some(content) = line.strip_prefix(margin) {
            if !content.is_empty() {
                out.push_str(indent);
                out.push_str(content);
            }
        } else if !margin.starts_with(line) {
            // A short blank line may contain a prefix of the margin. A different
            // prefix is invalid C# and cannot be safely shifted.
            return None;
        }
        start = end
            + if text[end..].starts_with("\r\n") {
                2
            } else {
                1
            };
        out.push_str(&text[end..start]);
    }
    out.push_str(indent);
    out.push_str(closing);
    Some(out)
}
