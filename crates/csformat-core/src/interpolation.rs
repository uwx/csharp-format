//! Spacing inside the holes of interpolated strings.
//!
//! An interpolated string is a single token for the layout engine. Its holes hold ordinary
//! expressions though, and `ReSharper` spaces them like any other code. [`format_holes`] runs
//! before layout, so that line widths are measured on the final text. [`lay_out_holes`]
//! indents holes that span several lines once the position of the string is known.
//!
//! Only whitespace between the tokens of the expression and of the alignment changes. The
//! literal text and the format specifier (`{x: N2 }`) reach the resulting string and are
//! never touched. The author's line breaks inside a hole are kept.

use std::borrow::Cow;
use std::ops::Range;

use crate::config::FormatOptions;
use crate::expr::precedence;
use crate::format::{indent_columns, lay_out_expression, spaced_tokens, split_margin};
use crate::lexer::{LexError, Lexed, Token, TokenKind, lex};

/// The parts of an interpolation hole, as byte ranges into its content.
pub(crate) struct Hole {
    pub expression: Range<usize>,
    pub alignment: Option<Range<usize>>,
    /// The format specifier with its colon; empty without one.
    pub format: Range<usize>,
}

/// Split the content of a hole (the text between its braces).
pub(crate) fn split_hole(content: &str, tokens: &[Token]) -> Hole {
    let mut depth = 0usize;
    let mut comma = None;
    let mut end = content.len();
    for token in tokens {
        match token.text(content) {
            "(" | "[" | "?[" | "{" => depth += 1,
            ")" | "]" | "}" => depth = depth.saturating_sub(1),
            "," if depth == 0 => comma = Some(token.start),
            // The comma separated type arguments: `{Foo<A, B>()}`.
            ">" | ">>" | ">>>" if depth == 0 => comma = None,
            ":" if depth == 0 => {
                end = token.start;
                break;
            }
            _ => {}
        }
    }
    Hole {
        expression: 0..comma.unwrap_or(end),
        alignment: comma.map(|comma| comma + 1..end),
        format: end..content.len(),
    }
}

/// A piece of code from a hole, and where its copy sits in the scratch document.
struct Segment {
    source: Range<usize>,
    scratch: Range<usize>,
}

/// Space the code in the interpolation holes of `source`.
pub(crate) fn format_holes<'a>(source: &'a str, options: &FormatOptions) -> Cow<'a, str> {
    if !["$\"", "$@\"", "@$\""]
        .iter()
        .any(|prefix| source.contains(prefix))
    {
        return Cow::Borrowed(source);
    }
    let lexed = lex(source);

    // Every hole becomes a statement of one scratch document, parsed once.
    let mut scratch = String::from("class C{async void M(){");
    let mut segments = Vec::new();
    for hole in &lexed.holes {
        let content = &source[hole.clone()];
        if is_plain(content) {
            continue;
        }
        let Lexed { tokens, errors, .. } = lex(content);
        let parts = split_hole(content, &tokens);
        if !is_well_formed(&parts, &tokens, &errors) {
            continue;
        }
        for part in std::iter::once(parts.expression).chain(parts.alignment) {
            let code = &content[part.clone()];
            if is_plain(code) || code.trim().is_empty() {
                continue;
            }
            scratch.push_str("\n_= ");
            let start = scratch.len();
            scratch.push_str(&format_holes(code, options));
            segments.push(Segment {
                source: hole.start + part.start..hole.start + part.end,
                scratch: start..scratch.len(),
            });
            // The line break ends a trailing `//` comment.
            scratch.push_str("\n;");
        }
    }
    if segments.is_empty() {
        return Cow::Borrowed(source);
    }
    scratch.push_str("}}");

    let (tokens, spaces) = spaced_tokens(&scratch, options);
    let mut out = String::with_capacity(source.len() + source.len() / 64);
    let mut copied = 0;
    let mut segments = segments.iter().peekable();
    for string in &lexed.tokens {
        if string.kind != TokenKind::String {
            continue;
        }
        let mut text = String::new();
        let mut from = string.start;
        while let Some(segment) = segments.next_if(|segment| segment.source.start < string.end) {
            text.push_str(&source[from..segment.source.start]);
            push_segment(&mut text, &scratch, &segment.scratch, &tokens, &spaces);
            from = segment.source.end;
            // `{i /* c */ }`: a space between a comment and the brace is kept.
            if text.ends_with("*/")
                && source[..from].ends_with([' ', '\t'])
                && source[from..].starts_with('}')
            {
                text.push(' ');
            }
        }
        if from == string.start {
            continue;
        }
        text.push_str(&source[from..string.end]);
        // Removing a space can join braces (`{new A { } }` in a raw string); the result
        // must still read as the same single literal.
        let check = lex(&text);
        if text != string.text(source) && check.errors.is_empty() && check.tokens.len() == 1 {
            out.push_str(&source[copied..string.start]);
            out.push_str(&text);
            copied = string.end;
        }
    }
    if copied == 0 {
        return Cow::Borrowed(source);
    }
    out.push_str(&source[copied..]);
    Cow::Owned(out)
}

/// Whether the code of a hole can be laid out: an unterminated literal would run on into
/// the code after it, and a directive needs a line of its own.
fn is_well_formed(parts: &Hole, tokens: &[Token], errors: &[LexError]) -> bool {
    let end = parts.format.start;
    errors.iter().all(|error| error.offset >= end)
        && tokens
            .iter()
            .all(|token| token.start >= end || token.kind != TokenKind::Directive)
}

/// Whether there is nothing to space: a name, a member access or a number.
fn is_plain(code: &str) -> bool {
    code.chars()
        .all(|ch| ch.is_alphanumeric() || matches!(ch, '_' | '.'))
}

fn push_segment(
    out: &mut String,
    scratch: &str,
    range: &Range<usize>,
    tokens: &[Token],
    spaces: &[bool],
) {
    let first = tokens.partition_point(|token| token.start < range.start);
    let last = tokens.partition_point(|token| token.start < range.end);
    let mut end = range.start;
    // A comment at the start of the hole is glued to the code behind it.
    let mut leading_comments = true;
    for i in first..last {
        let token = &tokens[i];
        let gap = &scratch[end..token.start];
        if token.gap.newlines > 0 {
            out.push_str(gap);
        } else if token.is_trivia() || !leading_comments && i > first && spaces[i] {
            out.push(' ');
        }
        leading_comments &= token.is_trivia();
        out.push_str(token.text(scratch));
        end = token.end;
    }
    let tail = &scratch[end..range.end];
    if tail.contains(['\n', '\r']) {
        out.push_str(tail);
    }
}

/// The text written so far, and the line it ends on.
struct Output<'o> {
    text: String,
    /// Indentation of the current line.
    indent: i32,
    column: i32,
    /// The current line starts with code from a hole rather than with literal text.
    in_code: bool,
    eol: &'static str,
    options: &'o FormatOptions,
}

impl Output<'_> {
    fn push(&mut self, text: &str, code: bool) {
        self.text.push_str(text);
        if let Some(line_break) = text.rfind('\n') {
            let line = &text[line_break + 1..];
            let (indent, rest) = split_margin(line, self.options);
            self.indent = indent;
            self.column = indent + width(rest);
            self.in_code = code;
        } else {
            self.column += width(text);
        }
    }

    fn break_line(&mut self, indent: i32) {
        let margin = indent_columns(self.options, usize::try_from(indent).unwrap_or(0));
        self.push(&format!("{}{margin}", self.eol), true);
    }
}

fn width(text: &str) -> i32 {
    i32::try_from(text.chars().count()).unwrap_or(i32::MAX)
}

/// Indent the lines inside the holes of the string literal `text`, which starts at `column`
/// of a line indented by `indent` columns.
pub(crate) fn lay_out_holes(
    text: &str,
    indent: i32,
    column: i32,
    options: &FormatOptions,
) -> String {
    let holes = if text.starts_with(['$', '@']) {
        let lexed = lex(text);
        if lexed.errors.is_empty() {
            lexed.holes
        } else {
            Vec::new()
        }
    } else {
        Vec::new()
    };
    let mut out = Output {
        text: String::with_capacity(text.len() + text.len() / 8),
        indent,
        column,
        in_code: false,
        eol: if text.contains("\r\n") { "\r\n" } else { "\n" },
        options,
    };
    let mut copied = 0;
    for hole in holes {
        let content = &text[hole.clone()];
        let Lexed { tokens, errors, .. } = lex(content);
        let parts = split_hole(content, &tokens);
        if !content[..parts.format.start].contains('\n')
            || !is_well_formed(&parts, &tokens, &errors)
        {
            continue;
        }
        out.push(&text[copied..hole.start], false);
        push_hole(&mut out, content, &parts, &tokens);
        copied = hole.end;
    }
    out.push(&text[copied..], false);
    out.text
}

/// Write a hole that spans several lines. Its code continues the line it opens on; a hole
/// that starts with a line break holds its code like a block instead.
fn push_hole(out: &mut Output, content: &str, parts: &Hole, tokens: &[Token]) {
    let unit = i32::try_from(out.options.indent_size).unwrap_or(4);
    // A line that already continues a hole is not indented further.
    let statement = if out.in_code {
        (out.indent - unit).max(0)
    } else {
        out.indent
    };
    for (index, part) in std::iter::once(&parts.expression)
        .chain(&parts.alignment)
        .enumerate()
    {
        let mut first = tokens.partition_point(|token| token.start < part.start);
        let last = tokens.partition_point(|token| token.start < part.end);
        if index > 0 {
            if tokens[first - 1].gap.newlines > 0 {
                out.break_line(statement + unit);
                out.in_code = true;
            }
            out.push(",", true);
        }
        let breaks = |i: usize| tokens[i].gap.newlines > 0;
        let block = index == 0 && first < last && breaks(first);
        let indent = statement + unit;
        // Comments in front of the expression are glued to it.
        while first < last && tokens[first].is_trivia() {
            let gap = tokens[first].gap;
            if gap.newlines > 0 {
                let stuck = out.options.stick_comment && gap.spaces == 0 && gap.tabs == 0;
                out.break_line(if stuck { 0 } else { indent });
            } else {
                out.push(" ", true);
            }
            out.push(tokens[first].text(content), true);
            first += 1;
        }
        if first == last {
            continue;
        }
        let code = &content[tokens[first].start..tokens[last - 1].end];
        let operators = Operators::read(content, &tokens[first..last]);
        let laid_out = if breaks(first) {
            out.break_line(indent);
            // `ReSharper` aligns operands two columns past the first line of a block.
            let column = if operators.logical {
                indent
            } else {
                indent + 2
            };
            lay_out_expression(code, indent, column, out.options)
        } else {
            let column = if operators.aligned {
                out.column
            } else {
                statement + unit
            };
            lay_out_expression(code, statement, column, out.options)
        };
        out.push(&laid_out, true);
        out.in_code &= !block;
    }
    let end = tokens.partition_point(|token| token.start < parts.format.start);
    let (closing, indent) = if parts.format.is_empty() {
        let code_end = end.checked_sub(1).map_or(0, |last| tokens[last].end);
        (content[code_end..].contains('\n'), statement)
    } else {
        (tokens[end].gap.newlines > 0, statement + unit)
    };
    if closing {
        out.break_line(indent);
    }
    out.push(&content[parts.format.clone()], false);
}

/// The binary operators of an expression outside of its delimiters.
struct Operators {
    /// Operands on lines of their own align with the first one. They do not when the line
    /// break comes in front of an operator that binds tighter than one after it.
    aligned: bool,
    /// Has a `&&` or `||`.
    logical: bool,
}

impl Operators {
    fn read(content: &str, tokens: &[Token]) -> Self {
        let mut depth = 0usize;
        let mut broken = None;
        let mut out = Self {
            aligned: true,
            logical: false,
        };
        for (i, token) in tokens.iter().enumerate() {
            let text = token.text(content);
            match text {
                "(" | "[" | "?[" | "{" => depth += 1,
                ")" | "]" | "}" => depth = depth.saturating_sub(1),
                "*" | "/" | "%" | "+" | "-" | "<<" | ">>" | ">>>" | "==" | "!=" | "&" | "^"
                | "|" | "&&" | "||" | "??"
                    if depth == 0 && i > 0 =>
                {
                    out.logical |= matches!(text, "&&" | "||");
                    match broken {
                        None if token.gap.newlines > 0 => broken = Some(precedence(text)),
                        Some(level) if precedence(text) > level => out.aligned = false,
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn holes(source: &str) -> String {
        format_holes(source, &FormatOptions::default()).into_owned()
    }

    #[test]
    fn format_specifier_and_literal_text_are_kept() {
        assert_eq!(
            holes(r#"$" a+b {{c+d}} { i+1 , -5 : N2 } ""#),
            r#"$" a+b {{c+d}} {i + 1,-5: N2 } ""#
        );
    }

    #[test]
    fn type_argument_comma_is_not_an_alignment() {
        assert_eq!(holes(r#"$"{Foo<A,B>( x,5 )}""#), r#"$"{Foo<A, B>(x, 5)}""#);
    }

    #[test]
    fn braces_of_raw_strings_are_not_joined() {
        let source = "$\"\"\"{new A{B=1} }\"\"\"";
        assert_eq!(holes(source), source);
    }

    #[test]
    fn nested_literal_may_span_lines() {
        let source = "$\"{a} {$\"{b\n+c}\"}\"";
        assert_eq!(lex(source).tokens.len(), 1);
        assert_eq!(
            lay_out_holes(source, 0, 0, &FormatOptions::default()),
            "$\"{a} {$\"{b\n          + c}\"}\""
        );
    }

    #[test]
    fn unterminated_strings_are_left_alone() {
        for source in ["$\"{a+b", "$\"{a+b}", "$\"\"\"{a+b}", "$\"{a+\"b}\""] {
            assert_eq!(holes(source), source);
        }
    }
}
