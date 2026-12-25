//! Self-verification of the formatter.
//!
//! Verification is intentionally independent of the layout code: it re-lexes the formatted
//! output and checks the properties we care about:
//!
//! * **Lossless** — the sequence of token kinds and the token text is unchanged, except for
//!   whitespace around the lines of a block comment, between the tokens of an interpolation
//!   hole and in the margin of a raw string.
//! * **Idempotent** — formatting the output again produces the same output.
//! * **No new lexical errors** — formatting cannot introduce unterminated literals etc.
//! * **No new parse errors** — the tree-sitter error count does not grow.
//! * **No panics** — callers run this per file; the engine itself never indexes blindly.
//!
//! The report is cheap to build and is used both by unit tests and the corpus harness.

use crate::config::FormatOptions;
use crate::format::format_source;
use crate::lexer::{Token, interpolations, lex};
use crate::syntax::{Syntax, interpolation_fragment};

/// Outcome of verifying one document.
#[derive(Clone, Debug, Default)]
pub struct VerifyReport {
    pub input_bytes: usize,
    pub output_bytes: usize,
    pub tokens: usize,
    pub changed: bool,
    pub lossless: bool,
    pub idempotent: bool,
    pub input_lex_errors: usize,
    pub output_lex_errors: usize,
    pub input_parse_errors: usize,
    pub output_parse_errors: usize,
    pub parse_error_regression: bool,
    pub ok: bool,
}

impl VerifyReport {
    #[must_use]
    pub fn summary(&self) -> String {
        format!(
            "{} tokens, {} -> {} bytes, changed={}, lossless={}, idempotent={}, lex {}->{}, parse {}->{}",
            self.tokens,
            self.input_bytes,
            self.output_bytes,
            self.changed,
            self.lossless,
            self.idempotent,
            self.input_lex_errors,
            self.output_lex_errors,
            self.input_parse_errors,
            self.output_parse_errors
        )
    }
}

/// Compares token text across formatting.
///
/// The final emitted newline can be absorbed by a trailing *unterminated* block comment
/// or raw string, because those tokens extend to end of file. In that case the output
/// token legitimately contains one more line break than the input token.
pub fn token_text_matches(input: &str, output: &str, is_last: bool) -> bool {
    if input == output {
        return true;
    }
    if input.starts_with("/*") && output.starts_with("/*") {
        // Unlike `str::lines`, `split` tells a trailing line break apart.
        if input
            .split('\n')
            .map(str::trim)
            .eq(output.split('\n').map(str::trim))
        {
            return true;
        }
    }
    let a = crate::raw_string::with_indent(input, "");
    let b = crate::raw_string::with_indent(output, "");
    if a.is_some() != b.is_some() {
        return false;
    }
    let left = a.as_deref().unwrap_or(input);
    let right = b.as_deref().unwrap_or(output);
    if left == right || interpolated_text_matches(left, right) {
        return true;
    }
    is_last
        && ((output.starts_with(input) && matches!(&output[input.len()..], "\n" | "\r\n"))
            || (input.starts_with(output) && matches!(&input[output.len()..], "\n" | "\r\n")))
}

/// Compare embedded code as tokens. Everything between expressions, including
/// formatting instructions after a colon, must match byte for byte.
fn interpolated_text_matches(left: &str, right: &str) -> bool {
    let (Some(a), Some(b)) = (interpolations(left), interpolations(right)) else {
        return false;
    };
    if a.is_empty() || a.len() != b.len() {
        return false;
    }
    let (mut last_a, mut last_b) = (0, 0);
    for (x, y) in a.iter().zip(&b) {
        if left[last_a..x.code.start] != right[last_b..y.code.start] {
            return false;
        }
        let (l, r) = (&left[x.code.clone()], &right[y.code.clone()]);
        if l != r && !interpolation_code_matches(l, r) {
            return false;
        }
        last_a = x.code.end;
        last_b = y.code.end;
    }
    left[last_a..] == right[last_b..]
}

fn interpolation_code_matches(left: &str, right: &str) -> bool {
    // A shift or conditional access remains one operator. In type context the
    // same spelling may represent consecutive generic or nullable-array delimiters.
    if [left, right]
        .iter()
        .any(|s| s.contains(">>") || s.contains("?["))
    {
        let (a, ar) = interpolation_fragment(left);
        let (b, br) = interpolation_fragment(right);
        let la = Syntax::parse(&a).lex_range(&a, ar);
        let lb = Syntax::parse(&b).lex_range(&b, br);
        return la.errors.is_empty()
            && lb.errors.is_empty()
            && tokens_match(&a, &la.tokens, &b, &lb.tokens, false);
    }
    let a = lex(left);
    let b = lex(right);
    a.errors.is_empty()
        && b.errors.is_empty()
        && tokens_match(left, &a.tokens, right, &b.tokens, false)
}

fn tokens_match(left: &str, a: &[Token], right: &str, b: &[Token], document: bool) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).enumerate().all(|(i, (p, q))| {
            p.kind == q.kind
                && token_text_matches(p.text(left), q.text(right), document && i + 1 == a.len())
        })
}

/// Format `source` and check the formatter's invariants.
#[must_use]
pub fn verify_source(source: &str, options: &FormatOptions) -> VerifyReport {
    let first = format_source(source, options);
    let mut input = lex(source);
    let mut output = lex(&first.output);
    let input_syntax = Syntax::parse(source);
    let output_syntax = Syntax::parse(&first.output);
    input_syntax.split_type_delimiters(source, &mut input.tokens);
    output_syntax.split_type_delimiters(&first.output, &mut output.tokens);

    let lossless = tokens_match(source, &input.tokens, &first.output, &output.tokens, true);

    let second = format_source(&first.output, options);
    let idempotent = second.output == first.output;

    let input_parse_errors = input_syntax.error_count();
    let output_parse_errors = output_syntax.error_count();
    let parse_error_regression = output_parse_errors > input_parse_errors;

    let ok = lossless
        && idempotent
        && output.errors.len() <= input.errors.len()
        && !parse_error_regression;

    VerifyReport {
        input_bytes: source.len(),
        output_bytes: first.output.len(),
        tokens: input.tokens.len(),
        changed: first.output != source,
        lossless,
        idempotent,
        input_lex_errors: input.errors.len(),
        output_lex_errors: output.errors.len(),
        input_parse_errors,
        output_parse_errors,
        parse_error_regression,
        ok,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_literal_comparison_preserves_data_tabs_and_suffixes() {
        let input = "\"\"\"\r\n\t\tvalue\r\n\t\t\t\r\n\t\t\"\"\"U8";
        let aligned = "\"\"\"\r\n    value\r\n    \t\r\n    \"\"\"U8";
        assert!(token_text_matches(input, aligned, false));
        assert!(!token_text_matches(
            input,
            &aligned.replace("value", "\tvalue"),
            false
        ));
        assert!(!token_text_matches(
            input,
            &aligned.replace("U8", "u8"),
            false
        ));
    }

    #[test]
    fn interpolation_comparison_preserves_literal_data_and_expression_tokens() {
        let source = r#"$"prefix { n /*same*/ + 1 ,5:  X  }""#;
        let compact = r#"$"prefix {n /*same*/+1,5:  X  }""#;
        assert!(token_text_matches(source, compact, false));
        for changed in ["prefix ", "/*same*/", "+", "1", ",5", "  X  "] {
            assert!(!token_text_matches(
                source,
                &compact.replace(changed, ""),
                false
            ));
        }
        assert!(!token_text_matches(
            r#"$"{@"a b"}""#,
            r#"$"{@"ab"}""#,
            false
        ));
        assert!(!token_text_matches(
            r#"$"{n >> 1}""#,
            r#"$"{n > > 1}""#,
            false
        ));
        assert!(token_text_matches(
            r#"$"{typeof(G<G<int> >)}""#,
            r#"$"{typeof(G<G<int>>)}""#,
            false
        ));
    }

    #[test]
    fn verifies_clean_source() {
        let report = verify_source(
            "class A{public void M(){int x=1;if(x>0){x++;}}}",
            &FormatOptions::default(),
        );
        assert!(report.ok, "{}", report.summary());
        assert!(report.lossless);
        assert!(report.idempotent);
        assert_eq!(report.parse_error_regression, false);
    }

    #[test]
    fn only_code_whitespace_may_change_inside_tokens() {
        let same = |a, b| token_text_matches(a, b, false);
        assert!(same(r#"$"{a+b,5:N2}""#, r#"$"{a + b, 5:N2}""#));
        assert!(same(r#"$"{F($"{a+b}")}""#, r#"$"{F($"{a + b}")}""#));
        assert!(same("/* a \n  b */", "/* a\n b */"));

        assert!(!same(r#"$"{a:N2}""#, r#"$"{a: N2}""#));
        assert!(!same(r#"$"a {b}""#, r#"$"a  {b}""#));
        assert!(!same(r#"$"{F($"a {b}")}""#, r#"$"{F($"a  {b}")}""#));
        assert!(!same(r#"$"{F("a b")}""#, r#"$"{F("ab")}""#));
        assert!(!same(r#"$"{a+ +b}""#, r#"$"{a++b}""#));
        assert!(!same("/* a  b */", "/* a b */"));
        assert!(!same("/* a\n\n b */", "/* a\n b */"));
        assert!(!same("// a ", "// a"));
    }

    #[test]
    fn verifies_broken_source() {
        let report = verify_source(
            "class A { void M( { int x = ; /* unterminated",
            &FormatOptions::default(),
        );
        assert!(report.lossless, "{}", report.summary());
        assert!(report.idempotent, "{}", report.summary());
        assert!(!report.parse_error_regression, "{}", report.summary());
    }

    #[test]
    fn verifies_raw_strings_and_directives() {
        let source = "#if DEBUG\r\nclass A{void M(){var s=\"\"\"\r\n a\r\n \"\"\";}}\r\n#endif\r\n";
        let report = verify_source(source, &FormatOptions::default());
        assert!(report.ok, "{}", report.summary());
    }
}
