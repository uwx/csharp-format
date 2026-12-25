//! Layout engine: turns the token stream into formatted source.
//!
//! The engine emits the original C# tokens with new spacing, line breaks and indentation.
//! The whitespace inside a token changes in three places only: the margins of raw strings
//! and block comments follow their line, and `interpolation` spaces the code in string holes.

use crate::config::{
    AlignIndentStyle, BraceCategory, EndOfLine, FormatOptions, IndentUnit, SameLinePlacement,
    SpecialIndent, WrapStyle,
};
use crate::expr::{self, BinaryAnchor, Expressions, FrameKind};
use crate::interpolation::{format_holes, lay_out_holes};
use crate::lexer::{Token, TokenKind, lex};
use crate::syntax::{
    AngleKind, AstInfo, AttributePlacement, BraceKind, BraceOwner, BracketKind, ColonKind,
    CommaKind, DeclKind, OperatorKind, ParenKind, QueryToken, SemicolonKind, StmtKind, Syntax,
    flags, should_separate,
};

/// Passes a document may take to settle: a break made for one construct can chop the
/// constructs around it, one nesting level per pass.
const MAX_PASSES: usize = 16;

/// Result of formatting one document.
#[derive(Clone, Debug, Default)]
pub struct FormatResult {
    pub output: String,
    pub changed: bool,
    pub lex_errors: usize,
    pub parse_errors: usize,
}

/// Format a complete C# document.
///
/// When the input already contains parse errors, tree-sitter's error recovery can make a
/// single pass non-canonical (the reformatted text parses differently). In that case we
/// reformat until the output is a fixed point so the idempotency guarantee holds; if it
/// never stabilises or its lexer or parser error count grows, we keep the original source.
#[must_use]
pub fn format_source(source: &str, options: &FormatOptions) -> FormatResult {
    let spaced = format_holes(source, options);
    let result = format_once(&spaced, options);
    if result.output == spaced {
        return FormatResult {
            changed: result.output != source,
            ..result
        };
    }

    // Some layout decisions depend on the shape of the previous pass (for example, whether a
    // declaration spans several lines). Iterate to a fixed point so formatting is idempotent
    // even when the first pass reshapes a construct.
    let lex_errors = result.lex_errors;
    let parse_errors = result.parse_errors;
    let mut output = result.output;
    let mut stable = false;
    for _ in 0..MAX_PASSES {
        let next = format_once(&output, options);
        if next.output == output {
            stable = next.parse_errors <= parse_errors && next.lex_errors <= lex_errors;
            break;
        }
        output = next.output;
    }

    if !stable {
        return FormatResult {
            changed: false,
            output: source.to_owned(),
            lex_errors,
            parse_errors,
        };
    }

    FormatResult {
        changed: output != source,
        output,
        lex_errors,
        parse_errors,
    }
}

/// The tokens of `source`, and whether a space precedes each of them on the same line.
pub(crate) fn spaced_tokens(source: &str, options: &FormatOptions) -> (Vec<Token>, Vec<bool>) {
    let mut tokens = lex(source).tokens;
    Syntax::parse(source).annotate(source, &mut tokens);
    let spaces = Layout::new(source, &tokens, options, false).space_before;
    (tokens, spaces)
}

/// Lay out the lines of an expression that starts at `column`, in a statement indented by
/// `indent` columns. The author's line breaks are kept.
pub(crate) fn lay_out_expression(
    code: &str,
    indent: i32,
    column: i32,
    options: &FormatOptions,
) -> String {
    let mut options = options.clone();
    options.wrap.enabled = false;
    // The line break keeps a trailing `//` comment away from the semicolon.
    let source = format!("_ = {code}\n;");
    let mut tokens = lex(&source).tokens;
    Syntax::parse(&source).annotate(&source, &mut tokens);
    let layout = Layout::new(&source, &tokens, &options, true);
    let mut emitter = Emitter::new(&source, &tokens, &options, &layout);
    emitter.eol = if code.contains("\r\n") { "\r\n" } else { "\n" };
    emitter.stack.push(Frame {
        open_indent: indent,
        content_indent: indent,
        kind: BraceKind::Block,
        case_indent: None,
        seq: 0,
    });
    emitter.anchor = Some(Anchor {
        token: 2,
        column,
        offset: 0,
    });
    for i in 0..tokens.len() - 1 {
        emitter.emit_token(i);
    }
    let start = emitter.anchor.map_or(0, |anchor| anchor.offset);
    emitter.out.split_off(start)
}

/// One formatting pass.
fn format_once(source: &str, options: &FormatOptions) -> FormatResult {
    let mut lexed = lex(source);
    let syntax = Syntax::parse(source);
    syntax.split_type_delimiters(source, &mut lexed.tokens);
    syntax.annotate(source, &mut lexed.tokens);

    let lex_errors = lexed.errors.len();
    let parse_errors = syntax.error_count();

    if lexed.tokens.is_empty() {
        let mut output = String::new();
        if lexed.has_bom && options.prefer_bom != Some(false) {
            output.push('\u{feff}');
        }
        return FormatResult {
            changed: output != source,
            output,
            lex_errors,
            parse_errors,
        };
    }

    let layout = Layout::new(source, &lexed.tokens, options, false);
    let mut emitter = Emitter::new(source, &lexed.tokens, options, &layout);
    emitter.run();

    let output = finish_output(emitter.out, emitter.eol, lexed.has_bom, options);
    FormatResult {
        changed: output != source,
        output,
        lex_errors,
        parse_errors,
    }
}

/// Precomputed facts about the token stream that the emitter needs.
struct Layout {
    /// For every brace token, the index of its partner (`usize::MAX` when unbalanced).
    brace_match: Vec<usize>,
    /// For every opening brace, whether the block was written on a single line and should
    /// stay that way.
    brace_inline: Vec<bool>,
    /// For an opening brace, whether its one-line initializer moves below the expression it
    /// belongs to because the two do not fit on one line.
    moved_brace: Vec<bool>,
    /// Whether the token sits inside (or closes) an inline block.
    inside_inline: Vec<bool>,
    /// Whether the token belongs to a construct whose written line breaks are being
    /// removed (`keep_existing_*_arrangement = false`).
    collapsed: Vec<bool>,
    /// For a parenthesis whose arrangement is not kept: the first token after the `(` and
    /// the `)` itself are written tight against their neighbours.
    paren_tight: Vec<bool>,
    /// `true` for a `<` that opens a generic argument or type parameter list.
    generic_open: Vec<bool>,
    /// `true` for a `>`/`>>`/`>>>` that closes such a list.
    generic_close: Vec<bool>,
    /// `true` for a token that may start a wrapped continuation line.
    wrap_candidate: Vec<bool>,
    /// For every `(`/`[`/`{`, the matching closer (and the reverse for closers).
    match_close: Vec<usize>,
    /// Innermost enclosing `(`, `[` or `{` for every token (`usize::MAX` at top level).
    enclosing_open: Vec<usize>,
    /// Whether the token sits inside a generic argument or type parameter list.
    inside_generics: Vec<bool>,
    /// For every token, the index of the `:` introducing its base list (`usize::MAX` when
    /// the token is not part of one).
    base_owner: Vec<usize>,
    /// For every token, the index of the first token of the declaration it belongs to
    /// (`usize::MAX` outside declarations).
    decl_owner: Vec<usize>,
    /// Start byte of the innermost expression whose continuation lines align with it
    /// (assignment value, `return`/`throw` value, expression body, control condition or
    /// ternary branch); `usize::MAX` outside such an expression.
    expr_owner: Vec<usize>,
    /// Expressions whose continuation lines are laid out as a unit.
    expressions: Expressions,
    /// Whether a space precedes each token; mirrors `space_between`, index 0 is `false`.
    space_before: Vec<bool>,
    /// Whether the file has a `namespace X;`.
    file_scoped_namespace: bool,
}

impl Layout {
    /// `in_hole`: the code stands in an interpolation hole, where one-line lambda bodies
    /// are never expanded.
    fn new(source: &str, tokens: &[Token], options: &FormatOptions, in_hole: bool) -> Self {
        let n = tokens.len();
        let mut brace_match = vec![usize::MAX; n];
        let mut brace_inline = vec![false; n];
        let mut inside_inline = vec![false; n];

        let mut stack: Vec<usize> = Vec::new();
        for (i, token) in tokens.iter().enumerate() {
            match token.text(source) {
                "{" => stack.push(i),
                "}" => {
                    if let Some(open) = stack.pop() {
                        brace_match[open] = i;
                        brace_match[i] = open;
                    }
                }
                _ => {}
            }
        }

        let mut match_close = vec![usize::MAX; n];
        let mut delimiters: Vec<usize> = Vec::new();
        for (i, token) in tokens.iter().enumerate() {
            match token.text(source) {
                // `?[` is a single token (null-conditional element access) but it still
                // opens a bracket.
                "(" | "[" | "?[" | "{" => delimiters.push(i),
                ")" | "]" | "}" => {
                    if let Some(open) = delimiters.pop() {
                        match_close[open] = i;
                        match_close[i] = open;
                    }
                }
                _ => {}
            }
        }

        if options.preserve_single_line_blocks {
            for open in 0..n {
                if tokens[open].text(source) != "{" {
                    continue;
                }
                let close = brace_match[open];
                if close == usize::MAX {
                    continue;
                }
                let mut single_line = true;
                for token in &tokens[open + 1..=close] {
                    if token.gap.newlines > 0
                        || token.text(source).contains('\n')
                        || token.text(source).contains('\r')
                        || token.kind == TokenKind::LineComment
                        || token.kind == TokenKind::Directive
                    {
                        single_line = false;
                        break;
                    }
                }
                let kind = tokens[open].ast.brace;
                let owner = tokens[open].ast.brace_owner;
                // ReSharper (Reformat Code, defaults) keeps object/collection
                // initializers, auto-property accessor lists, accessor bodies and
                // lambda bodies on one line, but always expands type, namespace,
                // method and control-flow blocks.
                let eligible = match kind {
                    // A pattern whose braces were moved below its type is expanded.
                    BraceKind::Pattern => {
                        tokens[open].gap.newlines == 0
                            || open == 0
                            || !matches!(tokens[open - 1].kind, TokenKind::Ident)
                    }
                    // `with` on a line of its own expands its braces.
                    BraceKind::Initializer => {
                        open == 0
                            || tokens[open - 1].text(source) != "with"
                            || (tokens[open - 1].gap.newlines == 0
                                && tokens[open].gap.newlines == 0)
                    }
                    // A kept switch-expression arrangement may stay on one line; otherwise
                    // the arms are always expanded.
                    BraceKind::SwitchExpression => options.keep.switch_expression_arrangement,
                    // Unclassified braces come from ERROR nodes (constructs tree-sitter
                    // cannot parse). Keep them as written instead of inventing a block
                    // layout, which would only widen the parse-error region.
                    BraceKind::Other | BraceKind::None => true,
                    BraceKind::AccessorList => accessor_list_is_auto(source, tokens, open, close),
                    // `keep_existing_enum_arrangement` / `keep_existing_embedded_block_
                    // arrangement` ask for the author's arrangement to survive.
                    BraceKind::EnumBody => options.keep.enum_arrangement,
                    BraceKind::Block => {
                        matches!(owner, BraceOwner::Accessor | BraceOwner::AnonymousMethod)
                            || (owner == BraceOwner::Lambda
                                && (in_hole
                                    || block_is_simple(
                                        source,
                                        tokens,
                                        open,
                                        close,
                                        &brace_match,
                                        &brace_inline,
                                    )))
                            || (owner == BraceOwner::Control
                                && options.keep.embedded_block_arrangement)
                    }
                    _ => false,
                };
                let expands = !in_hole && tokens[open + 1].is_trivia();
                brace_inline[open] = single_line && eligible && !expands;
            }
        }

        // `place_*_on_single_line` both joins simple constructs written over several lines
        // and expands the ones the options turn off.
        let place = &options.place;
        let inline_limit = if options.wrap.enabled {
            options.wrap.max_length.or(options.max_line_length)
        } else {
            None
        };
        // Inner braces first: a body stays simple around a lambda that is joined itself.
        for open in (0..n).rev() {
            if tokens[open].text(source) != "{" {
                continue;
            }
            let close = brace_match[open];
            if close == usize::MAX {
                continue;
            }
            match tokens[open].ast.brace {
                BraceKind::Block => {
                    let owner = tokens[open].ast.brace_owner;
                    // A kept embedded block arrangement wins over the `place_` option.
                    if owner == BraceOwner::Control && options.keep.embedded_block_arrangement {
                        continue;
                    }
                    let collapse = match owner {
                        BraceOwner::Accessor => place.simple_accessor_on_single_line,
                        // Holes of interpolated strings keep the author's arrangement.
                        BraceOwner::Lambda if in_hole => continue,
                        BraceOwner::Lambda | BraceOwner::AnonymousMethod => {
                            place.simple_anonymousmethod_on_single_line
                                && options.preserve_single_line_blocks
                                && lambda_fits(
                                    source,
                                    tokens,
                                    open,
                                    close,
                                    inline_limit,
                                    options.continuation_indent_size,
                                )
                        }
                        BraceOwner::Method
                        | BraceOwner::Constructor
                        | BraceOwner::Destructor
                        | BraceOwner::Operator
                        | BraceOwner::LocalFunction => place.simple_method_on_single_line,
                        BraceOwner::Control => place.simple_embedded_block_on_same_line,
                        _ => continue,
                    };
                    brace_inline[open] = collapse
                        && block_is_simple(
                            source,
                            tokens,
                            open,
                            close,
                            &brace_match,
                            &brace_inline,
                        );
                }
                BraceKind::AccessorList => {
                    let (bodyless, simple) = accessor_list_flags(
                        source,
                        tokens,
                        open,
                        close,
                        &brace_match,
                        &brace_inline,
                    );
                    brace_inline[open] = comments_stay_inline(source, tokens, open, close)
                        && (bodyless || simple)
                        && ((bodyless && place.abstract_accessorholder_on_single_line)
                            || (simple && place.simple_accessorholder_on_single_line));
                }
                _ => {}
            }
        }

        // `keep_existing_*_arrangement = false` pulls the written line breaks back out of a
        // construct. Initializers, patterns and list/collection literals are re-flowed onto
        // one line when they hold nothing but simple tokens; for parentheses only the
        // breaks next to the delimiters are removed, because ReSharper treats the list
        // elements as user line breaks (`keep_user_linebreaks`).
        let mut collapsed = vec![false; n];
        let mut paren_tight = vec![false; n];
        let keep = &options.keep;
        // A construct is only re-flowed when the result fits on one line.
        let limit = if options.wrap.enabled {
            options.wrap.max_length.or(options.max_line_length)
        } else {
            None
        };
        for open in 0..n {
            let ast = tokens[open].ast;
            let text = tokens[open].text(source);
            let close = match_close[open];
            if text == "(" {
                let tighten = match ast.paren {
                    ParenKind::ArgumentList => !keep.invocation_parens_arrangement,
                    ParenKind::ParameterList | ParenKind::BracketedParameterList => {
                        !keep.declaration_parens_arrangement
                    }
                    ParenKind::PrimaryConstructorParameterList => {
                        !keep.declaration_parens_arrangement
                            || !keep.primary_constructor_declaration_parens_arrangement
                    }
                    _ if ast.lambda_parameter_list => {
                        !keep.lambda_and_anonymous_function_parens_arrangement
                    }
                    _ => false,
                };
                if !tighten || close == usize::MAX || !range_has_no_trivia(tokens, open, close) {
                    continue;
                }
                if let Some(first) = (open + 1..close).find(|&j| !tokens[j].is_trivia()) {
                    paren_tight[first] = true;
                }
                paren_tight[close] = true;
                // `delegate` and its parameter list form one unit.
                if ast.lambda_parameter_list && prev_code_is(tokens, source, open, "delegate") {
                    paren_tight[open] = true;
                }
                continue;
            }
            let collapse = match text {
                "{" => match ast.brace {
                    BraceKind::Initializer => !keep.initializer_arrangement,
                    BraceKind::Pattern => !keep.property_patterns_arrangement,
                    _ => false,
                },
                "[" => {
                    matches!(
                        ast.bracket,
                        BracketKind::ListPattern | BracketKind::CollectionExpression
                    ) && !keep.list_patterns_arrangement
                }
                _ => false,
            };
            if !collapse
                || close == usize::MAX
                || !range_collapsible(source, tokens, open, close)
                || !fits_on_one_line(source, tokens, open, close, limit)
            {
                continue;
            }
            for slot in &mut collapsed[open..=close] {
                *slot = true;
            }
            if text == "{" {
                brace_inline[open] = true;
            }
        }

        // An anonymous method keeps its body expanded while its parameter list (or the
        // `delegate` keyword) spans several lines.
        for open in 0..n {
            if tokens[open].text(source) != "{" {
                continue;
            }
            if tokens[open].ast.brace_owner != BraceOwner::AnonymousMethod || !brace_inline[open] {
                continue;
            }
            let mut j = open;
            while j > 0 && tokens[j].text(source) != "delegate" {
                j -= 1;
            }
            if tokens[j].text(source) != "delegate" {
                continue;
            }
            if (j + 1..open).any(|k| tokens[k].gap.newlines > 0 && !paren_tight[k]) {
                brace_inline[open] = false;
            }
        }

        // An initializer whose body no longer fits is re-flowed: ReSharper moves its brace
        // down and wraps the elements instead of keeping the one-line form.
        let reflow_limit = if options.wrap.enabled {
            options.wrap.max_length.or(options.max_line_length)
        } else {
            None
        };
        let mut moved_brace = vec![false; n];
        // End of the last initializer that moved; the ones inside it move along.
        let mut moved_until = 0;
        for open in 0..n {
            if !brace_inline[open]
                || tokens[open].ast.brace != BraceKind::Initializer
                || open < moved_until
            {
                continue;
            }
            let close = brace_match[open];
            if close == usize::MAX {
                continue;
            }
            let overflows = reflow_limit
                .is_some_and(|limit| single_line_width(source, tokens, open, close) > limit);
            // A re-flowed initializer also expands when its element limit forces breaks.
            let limited = !options.keep.initializer_arrangement
                && options
                    .wrap
                    .max_initializer_elements_on_line
                    .is_some_and(|max| top_level_elements(source, tokens, open, close) > max);
            // An initializer that fits below its expression moves there in one piece.
            let creates_named = open > 0 && tokens[open - 1].text(source) != "new";
            moved_brace[open] = overflows
                && !limited
                && tokens[open].gap.newlines == 0
                && tokens[open - 1].text(source) != "]"
                && (creates_named
                    || (inside_lambda_argument(source, tokens, open)
                        && !(options.wrap.before_arrow_with_expressions
                            && reflow_limit.is_some_and(|limit| {
                                line_indentation(source, tokens[open].start)
                                    + options.continuation_indent_size
                                    + (tokens[close].end - tokens[open - 2].start)
                                    <= limit
                            }))))
                && reflow_limit.is_some_and(|limit| {
                    let width = tokens[close].end - tokens[open].start + 1;
                    line_indentation(source, tokens[open].start)
                        + options.continuation_indent_size
                        + width
                        <= limit
                });
            if moved_brace[open] {
                moved_until = close;
            }
            if (overflows && !moved_brace[open]) || limited {
                brace_inline[open] = false;
            }
            if limited {
                // The limits of a re-flowed initializer re-expand it.
                for slot in &mut collapsed[open..=close] {
                    *slot = false;
                }
            }
        }

        // A `with` expression whose target spans lines expands its braces and is indented like
        // a broken call chain, unless the target is parenthesized.
        let mut with_ends = vec![None; n];
        for with in 1..n.saturating_sub(1) {
            let open = with + 1;
            if in_hole
                || tokens[with].text(source) != "with"
                || tokens[open].ast.brace != BraceKind::Initializer
                || brace_match[open] == usize::MAX
            {
                continue;
            }
            let start = with_target(source, tokens, &match_close, with);
            let mut spans_lines = false;
            let mut j = start;
            while j < with && !spans_lines {
                let braces = tokens[j].text(source) == "{";
                spans_lines = (j > start && tokens[j].gap.newlines > 0 && !collapsed[j])
                    || (braces && !brace_inline[j])
                    || tokens[j].text(source).contains('\n');
                j = if braces && brace_inline[j] && brace_match[j] != usize::MAX {
                    brace_match[j] + 1
                } else {
                    j + 1
                };
            }
            if spans_lines {
                brace_inline[open] = false;
                let grouped = tokens[start].text(source) == "(" && match_close[start] + 1 == with;
                if !grouped {
                    with_ends[with] = Some(brace_match[open] + 1);
                }
            }
        }

        let mut inline_depth = 0usize;
        for (i, token) in tokens.iter().enumerate() {
            let text = token.text(source);
            let mut closing_inline = false;
            if text == "}" {
                let open = brace_match[i];
                if open != usize::MAX && brace_inline[open] {
                    closing_inline = true;
                    inline_depth = inline_depth.saturating_sub(1);
                }
            }
            inside_inline[i] = inline_depth > 0 || closing_inline;
            if text == "{" && brace_inline[i] {
                inline_depth += 1;
            }
        }

        let mut generic_open = vec![false; n];
        let mut generic_close = vec![false; n];
        let mut depth = 0i32;
        for i in 0..n {
            let text = tokens[i].text(source);
            if text == "<" {
                let ast = tokens[i].ast;
                let fallback = looks_like_generic_open(source, tokens, i)
                    && match ast.angle {
                        AngleKind::None | AngleKind::Operator => {
                            ast.operator != OperatorKind::Binary
                                || generic_close_ahead(source, tokens, i)
                        }
                        _ => false,
                    };
                let opens = matches!(
                    ast.angle,
                    AngleKind::GenericOpen | AngleKind::TypeParameterOpen
                ) || ast.operator == OperatorKind::FunctionPointer
                    || fallback;
                if opens {
                    generic_open[i] = true;
                    depth += 1;
                }
            } else if !text.is_empty() && text.bytes().all(|b| b == b'>') {
                let ast = tokens[i].ast;
                let closes = depth > 0
                    || matches!(
                        ast.angle,
                        AngleKind::GenericClose | AngleKind::TypeParameterClose
                    );
                if closes {
                    generic_close[i] = true;
                    depth = (depth - text.len() as i32).max(0);
                }
            }
        }

        let expressions = expr::read(
            source,
            tokens,
            options.wrap.before_ternary_opsigns,
            options.wrap.enabled
                && options.wrap.before_binary_opsign
                && options.wrap.chained_binary_expressions == WrapStyle::ChopIfLong,
            &with_ends,
            &generic_open,
            &generic_close,
            |i| {
                let text = tokens[i].text(source);
                is_binary_op(source, tokens, i)
                    && !is_assignment_operator(text)
                    && tokens[i - 1].text(source) != "operator"
            },
        );

        let mut wrap_candidate = vec![false; n];
        for i in 1..n {
            let token = &tokens[i];
            if token.is_trivia() || token.kind == TokenKind::Directive || inside_inline[i] {
                continue;
            }
            let prev = &tokens[i - 1];
            if prev.is_trivia() {
                continue;
            }
            let pt = prev.text(source);
            let ct = token.text(source);
            if pt.contains('\n') || ct.contains('\n') {
                continue;
            }
            // Only break where a structural newline is not already implied and where
            // `is_continuation` will indent the following run of tokens.
            if matches!(
                pt,
                "{" | ";" | "}" | "else" | "catch" | "finally" | "(" | "["
            ) {
                continue;
            }
            // A base-list colon is a wrap point on either side of the colon.
            if pt == ":" && !matches!(prev.ast.colon, ColonKind::BaseList | ColonKind::Constraint) {
                continue;
            }
            if matches!(ct, "{" | "}" | ";" | ",") {
                continue;
            }
            if ct == ":" && token.ast.colon != ColonKind::BaseList {
                continue;
            }
            let after_comma = pt == ","
                && matches!(
                    prev.ast.comma,
                    CommaKind::ArgumentList
                        | CommaKind::ParameterList
                        | CommaKind::AttributeArguments
                        | CommaKind::Tuple
                        | CommaKind::CollectionExpression
                        | CommaKind::BaseList
                        | CommaKind::VariableDeclaration
                        | CommaKind::Constraints
                        | CommaKind::Initializer
                        | CommaKind::Other
                );
            let before_operator = options.wrap.before_binary_opsign
                && token.ast.operator == OperatorKind::Binary
                && !is_assignment_operator(ct);
            let after_operator = !options.wrap.before_binary_opsign
                && prev.ast.operator == OperatorKind::Binary
                && !is_assignment_operator(pt);
            let after_assignment = !options.wrap.before_eq && is_assignment_operator(pt);
            let before_assignment = options.wrap.before_eq && is_assignment_operator(ct);
            let before_ternary =
                options.wrap.before_ternary_opsigns && token.ast.operator == OperatorKind::Ternary;
            let before_arrow = options.wrap.before_arrow_with_expressions && ct == "=>";
            // The `=>` of a switch arm never starts a line.
            let before_arrow = before_arrow && !token.ast.has(flags::SWITCH_EXPRESSION)
                || before_arrow && token.ast.has(flags::LAMBDA);
            // The operators of a pattern (`is A or B`) fill the line.
            let before_pattern = matches!(ct, "or" | "and") && token.ast.pattern_operator;
            let before_member = matches!(ct, "." | "?." | "->")
                && options.wrap.chained_method_calls
                && !expressions.head_dot[i];
            let after_dot =
                options.wrap.after_dot_in_method_calls && matches!(pt, "." | "?." | "->");
            // Whether the break happens before or after the colon depends on the current
            // line, so `should_wrap` decides it; both sides are candidates.
            let before_extends = ct == ":" && token.ast.colon == ColonKind::BaseList;
            let after_extends = pt == ":" && prev.ast.colon == ColonKind::BaseList;
            // A constraint clause wraps as a unit, so `where` is always a break point.
            let before_constraint = ct == "where" && token.ast.has(flags::CONSTRAINT);
            let after_constraint_colon = pt == ":" && prev.ast.colon == ColonKind::Constraint;
            // `new()` in a constraint clause breaks before its `(` when `new` still fits.
            let before_ctor_paren =
                ct == "(" && token.ast.paren == ParenKind::ConstructorConstraint;
            let before_langle = options.wrap.before_type_parameter_langle
                && ct == "<"
                && token.ast.angle == AngleKind::TypeParameterOpen;
            let query_clause = matches!(
                token.ast.query_token,
                QueryToken::Clause(_) | QueryToken::Into(_)
            ) && options.query_wrap_style() == WrapStyle::WrapIfLong;
            wrap_candidate[i] = query_clause
                || after_comma
                || before_operator
                || after_operator
                || after_assignment
                || before_assignment
                || before_ternary
                || before_arrow
                || before_member
                || before_pattern
                || after_dot
                || before_extends
                || after_extends
                || before_constraint
                || after_constraint_colon
                || before_ctor_paren
                || before_langle;
        }

        let file_scoped_namespace = tokens
            .iter()
            .position(|token| token.text(source) == "namespace")
            .is_some_and(|start| {
                tokens[start..]
                    .iter()
                    .map(|token| token.text(source))
                    .find(|text| matches!(*text, "{" | ";"))
                    == Some(";")
            });

        let mut enclosing_open = vec![usize::MAX; n];
        let mut inside_generics = vec![false; n];
        let mut open_stack: Vec<usize> = Vec::new();
        let mut angle_depth = 0usize;
        for (i, token) in tokens.iter().enumerate() {
            let text = token.text(source);
            enclosing_open[i] = open_stack.last().copied().unwrap_or(usize::MAX);
            if generic_open[i] {
                angle_depth += 1;
                inside_generics[i] = true;
            } else if generic_close[i] {
                inside_generics[i] = angle_depth > 0;
                let closed = text.chars().filter(|c| *c == '>').count().max(1);
                angle_depth = angle_depth.saturating_sub(closed);
            } else {
                inside_generics[i] = angle_depth > 0;
            }
            match text {
                "(" | "[" | "?[" | "{" => open_stack.push(i),
                ")" | "]" | "}" => {
                    open_stack.pop();
                }
                _ => {}
            }
        }

        // Track the `:` of a base list and the start of a variable declaration so the
        // emitter can chop `class C : A, B` and `int a = 1, b = 2` consistently.
        let mut base_owner = vec![usize::MAX; n];
        let mut decl_owner = vec![usize::MAX; n];
        let mut base_cur = usize::MAX;
        let mut decl_cur = usize::MAX;
        // Declarations around the open parentheses and brackets.
        let mut outer_decls: Vec<usize> = Vec::new();
        for i in 0..n {
            let text = tokens[i].text(source);
            match text {
                "{" | "}" | ";" | "where" => {
                    base_cur = usize::MAX;
                    decl_cur = usize::MAX;
                }
                "(" | "[" => {
                    outer_decls.push(decl_cur);
                    decl_cur = usize::MAX;
                }
                ")" | "]" => decl_cur = outer_decls.pop().unwrap_or(usize::MAX),
                _ => {}
            }
            if text == ":" && tokens[i].ast.colon == ColonKind::BaseList {
                base_cur = i;
            }
            if decl_cur == usize::MAX && !text.is_empty() && !matches!(text, "{" | "}" | ";") {
                decl_cur = i;
            }
            base_owner[i] = base_cur;
            decl_owner[i] = decl_cur;
        }

        // Track the innermost expression whose continuation lines align with it. An entry
        // lives from the introducing token (`=`, `return`, an expression body, ...) to the
        // end of the statement or of the delimiter that contains it.
        let mut expr_owner = vec![usize::MAX; n];
        let mut anchors: Vec<(usize, i32)> = Vec::new();
        let mut depth = 0i32;
        for i in 0..n {
            let token = &tokens[i];
            let text = token.text(source);
            // `depth` counts the open delimiters; an expression introduced just inside one
            // lives on that level, so the matching closer ends it.
            let opener = matches!(text, "(" | "[" | "{");
            if opener {
                depth += 1;
            } else if matches!(text, ")" | "]" | "}") {
                depth -= 1;
                anchors.retain(|&(_, open)| open <= depth);
            } else if text == ";" {
                anchors.retain(|&(_, open)| open < depth);
            }
            if anchors_expression(token, source) {
                // The anchor owns the run of tokens that follows it.
                let key = (i + 1..n)
                    .find(|&next| !tokens[next].is_trivia())
                    .map_or(usize::MAX, |next| tokens[next].start);
                expr_owner[i] = key;
                anchors.push((key, depth));
            } else {
                expr_owner[i] = anchors.last().map_or(usize::MAX, |&(key, _)| key);
            }
        }

        let mut layout = Self {
            file_scoped_namespace,
            expressions,
            brace_match,
            brace_inline,
            moved_brace,
            inside_inline,
            collapsed,
            paren_tight,
            generic_open,
            generic_close,
            wrap_candidate,
            match_close,
            enclosing_open,
            inside_generics,
            base_owner,
            decl_owner,
            expr_owner,
            space_before: Vec::new(),
        };
        layout.space_before = (0..n)
            .map(|i| i > 0 && space_between(source, tokens, &layout, options, i))
            .collect();
        layout
    }

    fn inline_close(&self, i: usize) -> bool {
        let open = self.brace_match[i];
        open != usize::MAX && self.brace_inline[open]
    }
}

/// True when every accessor in an accessor list has a semicolon body (an auto-property).
///
/// `{ get; set; }` is kept on one line; `{ get => x; set { } }` is expanded.
/// Whether the token introduces an expression whose continuation lines align with it: an
/// assignment value, a `return`/`throw` value, an expression body, a control statement's
/// condition, or the false branch of a conditional expression.
fn anchors_expression(token: &Token, source: &str) -> bool {
    match token.text(source) {
        "=" | "return" | "throw" => true,
        // An expression body and a lambda body both align their continuations under the
        // body, not under the declaration or the enclosing argument.
        "=>" => true,
        // A parenthesised group starts a new alignment scope: an inner binary chain aligns
        // with the first token inside the parentheses.
        "(" => true,
        ":" => token.ast.colon == ColonKind::Ternary,
        // The true branch of a conditional expression indents past the `?` like any other
        // expression continuation.
        "?" => token.ast.operator == OperatorKind::Ternary,
        _ => false,
    }
}

/// Whether token `i` starts a type-parameter constraint clause.
fn token_kind_is_where_clause(tokens: &[Token], source: &str, i: usize) -> bool {
    tokens[i].text(source) == "where" && tokens[i].ast.has(flags::CONSTRAINT)
}

/// Whether the block `open..close` holds at most one simple statement (an expression or a
/// control transfer) on a single line: no comments, no directives and no nested blocks.
fn block_is_simple(
    source: &str,
    tokens: &[Token],
    open: usize,
    close: usize,
    brace_match: &[usize],
    brace_inline: &[bool],
) -> bool {
    if tokens[open + 1].is_trivia() {
        return false;
    }
    let simple = match tokens[open + 1].ast.stmt_start {
        // `Other` is an empty statement or a local function.
        StmtKind::Other => tokens[open + 1].text(source) == ";",
        StmtKind::Expression | StmtKind::None => true,
        kind => kind.is_control_transfer(),
    };
    if !simple {
        return false;
    }
    let mut statements = 0usize;
    let mut depth = 0i32;
    // End of the inner braces that are joined onto one line; their breaks do not count.
    let mut joined = open;
    for (j, token) in tokens.iter().enumerate().take(close).skip(open + 1) {
        if token.is_trivia() && !is_inline_comment(source, token) {
            return false;
        }
        if brace_inline[j] && brace_match[j] != usize::MAX {
            joined = joined.max(brace_match[j]);
        }
        if j > open + 1 && token.gap.newlines > 0 && j > joined {
            return false;
        }
        match token.text(source) {
            ";" if depth == 0 => statements += 1,
            "(" | "[" | "?[" | "{" => depth += 1,
            ")" | "]" | "}" => depth -= 1,
            _ => {}
        }
    }
    statements <= 1
}

/// Whether the lambda or anonymous method with the body `open..=close` fits on one line, either where it is or
/// behind a break in front of it. A lambda whose head spans lines or holds a comment does not.
fn lambda_fits(
    source: &str,
    tokens: &[Token],
    open: usize,
    close: usize,
    limit: Option<usize>,
    continuation: usize,
) -> bool {
    // The head: `async (a, b) =>` or `delegate(int a)`.
    let arrow = tokens[..open]
        .iter()
        .rposition(|token| !token.is_trivia())
        .unwrap_or(0);
    let mut start = arrow;
    let mut depth = 0usize;
    while start > 0 {
        let before = tokens[start - 1].text(source);
        match before {
            ")" | "]" | "}" => depth += 1,
            "(" | "[" | "{" if depth == 0 => break,
            "(" | "[" | "{" => depth -= 1,
            "," | "=" | "+=" | "-=" | ":" | "?" | "??" | "??=" | "=>" | "return" | ";"
                if depth == 0 =>
            {
                break;
            }
            _ => {}
        }
        start -= 1;
    }
    if tokens[(start + 1).min(open)..open].iter().any(|token| {
        token.gap.newlines > 0 || (token.is_trivia() && !is_inline_comment(source, token))
    }) || (tokens[open].gap.newlines > 0 && tokens[open - 1].kind == TokenKind::LineComment)
    {
        return false;
    }
    let Some(limit) = limit else {
        return true;
    };
    // The closing delimiters and separators behind the body stay on its line.
    let tail = tokens[close + 1..]
        .iter()
        .take_while(|token| matches!(token.text(source), ")" | "]" | "," | ";"))
        .take_while(|token| token.gap.newlines == 0)
        .count();
    let mut width = 0;
    for (offset, token) in tokens[start..=close + tail].iter().enumerate() {
        let gap = token.gap.newlines > 0 || token.gap.spaces > 0 || token.gap.tabs > 0;
        width += usize::from(offset > 0 && gap) + token.text(source).chars().count();
        if width > limit {
            return false;
        }
    }
    let line = source[..tokens[start].start]
        .rfind('\n')
        .map_or(0, |newline| newline + 1);
    let column = tokens[start].start - line;
    // ReSharper leaves the `;` out when it decides about breaking a call chain. One that
    // only the `;` pushes over the limit is not broken, so the body has to give way.
    let text = |back: usize| start.checked_sub(back).map(|j| tokens[j].text(source));
    let follows_call = text(1) == Some("(") && text(3) == Some(".") && text(4) == Some(")");
    let next = close + tail + 1;
    if follows_call
        || tokens
            .get(next)
            .is_some_and(|token| token.text(source) == ".")
    {
        let mut total = column + width;
        for token in tokens[next..].iter().take_while(|_| tail > 0) {
            if token.gap.newlines > 0 || total > limit + 1 || source[..token.start].ends_with(';') {
                break;
            }
            total += token.text(source).chars().count()
                + usize::from(token.gap.spaces > 0 || token.gap.tabs > 0);
        }
        // Another lambda in the statement line leaves the break to the chain.
        let other = |tokens: &[Token]| {
            tokens
                .iter()
                .take_while(|token| token.text(source) != ";")
                .any(|token| token.text(source) == "=>")
        };
        let first = tokens[..start]
            .iter()
            .rposition(|token| token.gap.newlines > 0)
            .unwrap_or(0);
        let ends = tokens[close + tail].text(source) == ";";
        let last = !other(&tokens[first..start]) && (ends || !other(&tokens[next..]));
        if total == limit + 1 && last {
            return false;
        }
    }
    if column + width <= limit {
        return true;
    }
    // An argument behind a comma can move to a line of its own, and so can a call that
    // follows another one (`.A().B(lambda)`).
    // There the closers count even when they sit on the next line, where the formatter itself
    // may have put them.
    let closers: usize = tokens[close + 1 + tail..]
        .iter()
        .map(|token| token.text(source))
        .take_while(|text| matches!(*text, ")" | "]" | "," | ";"))
        .map(str::len)
        .sum();
    let below = line_indentation(source, tokens[start].start) + continuation + closers;
    match text(1) {
        Some(",") => below + width <= limit,
        Some("(") if follows_call => {
            below + (tokens[start].start - tokens[start - 3].start) + width <= limit
        }
        _ => false,
    }
}

fn is_parameter_list(ast: &AstInfo) -> bool {
    ast.lambda_parameter_list
        || matches!(
            ast.paren,
            ParenKind::ParameterList
                | ParenKind::BracketedParameterList
                | ParenKind::PrimaryConstructorParameterList
        )
}

/// First token of the expression that the `with` at index `with` copies.
fn with_target(source: &str, tokens: &[Token], match_close: &[usize], with: usize) -> usize {
    let mut start = with;
    let mut angles = 0usize;
    while start > 0 {
        let before = start - 1;
        let text = tokens[before].text(source);
        match text {
            ")" | "]" | "}" if match_close[before] != usize::MAX => {
                start = match_close[before];
                continue;
            }
            ">" | ">>" | ">>>" => angles += text.len(),
            "<" if angles > 0 => angles -= 1,
            "." | "?." | "::" | "!" | "new" | "this" | "base" | "with" => {}
            _ if angles > 0 || tokens[before].kind == TokenKind::Ident => {}
            _ => break,
        }
        start = before;
    }
    start
}

/// Whether the first code token before `i` is `word`.
fn prev_code_is(tokens: &[Token], source: &str, i: usize, word: &str) -> bool {
    let mut j = i;
    while j > 0 {
        j -= 1;
        if tokens[j].is_trivia() {
            continue;
        }
        return tokens[j].text(source) == word;
    }
    false
}

/// Whether the token is a one-line block comment behind other code.
fn is_inline_comment(source: &str, token: &Token) -> bool {
    token.kind == TokenKind::BlockComment
        && token.gap.newlines == 0
        && !token.text(source).contains('\n')
}

/// Whether the comments in the braces `open..close` let them stay on one line: `ReSharper`
/// expands braces that start with a comment.
fn comments_stay_inline(source: &str, tokens: &[Token], open: usize, close: usize) -> bool {
    !tokens[open + 1].is_trivia()
        && tokens[open + 1..close]
            .iter()
            .all(|token| !token.is_trivia() || is_inline_comment(source, token))
}

/// Whether `open..close` holds no comments or directives.
fn range_has_no_trivia(tokens: &[Token], open: usize, close: usize) -> bool {
    tokens[open + 1..close]
        .iter()
        .all(|token| !token.kind.is_comment() && token.kind != TokenKind::Directive)
}

/// Whether the whole range `open..=close` can be re-flowed onto one line: no comments,
/// directives, statements or nested blocks.
fn range_collapsible(source: &str, tokens: &[Token], open: usize, close: usize) -> bool {
    for token in &tokens[open + 1..close] {
        if token.kind.is_comment() || token.kind == TokenKind::Directive {
            return false;
        }
        let text = token.text(source);
        if text.contains('\n') || text == ";" {
            return false;
        }
        if text == "{" && !matches!(token.ast.brace, BraceKind::Initializer | BraceKind::Pattern) {
            return false;
        }
    }
    true
}

/// Number of elements in the list delimited by `open..close`.
fn top_level_elements(source: &str, tokens: &[Token], open: usize, close: usize) -> usize {
    let mut depth = 0i32;
    let mut count = 1usize;
    for token in &tokens[open + 1..close] {
        match token.text(source) {
            "(" | "[" | "?[" | "{" => depth += 1,
            ")" | "]" | "}" => depth -= 1,
            "," if depth == 0 => count += 1,
            _ => {}
        }
    }
    count
}

/// Width of `open..=close` as written in the source, including the column `open` starts at.
fn single_line_width(source: &str, tokens: &[Token], open: usize, close: usize) -> usize {
    let prefix = source
        .get(..tokens[open].start)
        .and_then(|head| head.rfind('\n'))
        .map_or(tokens[open].start, |newline| {
            tokens[open].start - newline - 1
        });
    let span = tokens[close].end.saturating_sub(tokens[open].start);
    prefix + span
}

/// Width of the indentation of the line that contains byte `at`.
fn line_indentation(source: &str, at: usize) -> usize {
    let start = source[..at].rfind('\n').map_or(0, |newline| newline + 1);
    source[start..]
        .bytes()
        .take_while(|byte| matches!(byte, b' ' | b'\t'))
        .count()
}

/// Whether the `new { … }` whose brace is at `open` is the body of a lambda.
fn inside_lambda_argument(source: &str, tokens: &[Token], open: usize) -> bool {
    open >= 2 && tokens[open - 2].text(source) == "=>"
}

/// Whether `open..=close` would stay within `limit` columns when written on one line.
/// The construct's own column is taken from the source; every token is separated by one
/// space, which over-estimates a little and therefore errs on the safe side.
fn fits_on_one_line(
    source: &str,
    tokens: &[Token],
    open: usize,
    close: usize,
    limit: Option<usize>,
) -> bool {
    let Some(limit) = limit else {
        return true;
    };
    let prefix = source
        .get(..tokens[open].start)
        .and_then(|head| head.rfind('\n'))
        .map_or_else(
            || tokens[open].start,
            |newline| tokens[open].start - newline - 1,
        );
    let mut width = prefix;
    for (offset, token) in tokens[open..=close].iter().enumerate() {
        if offset > 0 {
            width += 1;
        }
        width += token.text(source).chars().count();
        if width > limit {
            return false;
        }
    }
    true
}

/// For an accessor list `open..close`: whether every accessor is body-less, and whether
/// every accessor body is a simple block.
fn accessor_list_flags(
    source: &str,
    tokens: &[Token],
    open: usize,
    close: usize,
    brace_match: &[usize],
    brace_inline: &[bool],
) -> (bool, bool) {
    let mut bodyless = true;
    let mut simple = true;
    let mut j = open + 1;
    while j < close {
        // An accessor with an expression body is not body-less, so it never counts as an
        // abstract accessor holder.
        if tokens[j].text(source) == "=>" {
            bodyless = false;
            j += 1;
            continue;
        }
        if tokens[j].text(source) == "{" {
            bodyless = false;
            let body_close = brace_match[j];
            if body_close == usize::MAX || body_close > close {
                simple = false;
                break;
            }
            if !block_is_simple(source, tokens, j, body_close, brace_match, brace_inline) {
                simple = false;
            }
            j = body_close + 1;
            continue;
        }
        j += 1;
    }
    (bodyless, simple)
}

fn accessor_list_is_auto(source: &str, tokens: &[Token], open: usize, close: usize) -> bool {
    tokens[open + 1..close]
        .iter()
        .all(|token| !matches!(token.text(source), "{" | "=>"))
}

/// The name of a preprocessor directive (`region` for `# region Name`), empty for any other
/// token.
fn directive_name(text: &str) -> &str {
    text.strip_prefix('#')
        .and_then(|rest| rest.split_whitespace().next())
        .unwrap_or("")
}

/// Assignment-like operators that end a prefix when wrapped after.
fn is_assignment_operator(text: &str) -> bool {
    matches!(
        text,
        "=" | "+="
            | "-="
            | "*="
            | "/="
            | "%="
            | "&="
            | "|="
            | "^="
            | "<<="
            | ">>="
            | ">>>="
            | "??="
            | "=>"
    )
}

/// Heuristic for `<` when tree-sitter did not classify the angle brackets (usually in code
/// that already contains parse errors).
fn looks_like_generic_open(source: &str, tokens: &[Token], i: usize) -> bool {
    let Some(prev) = i.checked_sub(1).map(|p| &tokens[p]) else {
        return false;
    };
    let prev_text = prev.text(source);
    if matches!(
        prev_text,
        "return" | "is" | "as" | "and" | "or" | "not" | "when" | "operator" | "case"
    ) {
        return false;
    }
    let Some(next) = tokens.get(i + 1) else {
        return false;
    };
    let next_text = next.text(source);
    if matches!(
        next_text,
        "=" | "<" | ">" | ";" | ")" | "]" | "}" | "," | "." | "|" | "&"
    ) {
        return false;
    }
    let named = matches!(
        prev.kind,
        TokenKind::Ident | TokenKind::Keyword | TokenKind::Number | TokenKind::String
    ) || matches!(prev_text, ">" | ">>" | ">>>" | "]" | ")" | "*");
    named
        && (next.kind == TokenKind::Ident
            || next.kind == TokenKind::Keyword
            || matches!(next_text, "(" | "[" | "@" | "?"))
}

/// Whether the `<` at `i` opens a type-argument list whose closing `>` is followed by a
/// shape that only a generic invocation/type can produce (`(`, `.`, `?.`, `[`, `)`, `?`).
fn generic_close_ahead(source: &str, tokens: &[Token], i: usize) -> bool {
    let mut angle = 0i32;
    let mut group = 0i32;
    for j in i..tokens.len() {
        let text = tokens[j].text(source);
        if !text.is_empty() && text.bytes().all(|b| b == b'>') {
            if group > 0 {
                continue;
            }
            angle -= text.len() as i32;
            if angle <= 0 {
                return tokens.get(j + 1).is_some_and(|next| {
                    matches!(
                        next.text(source),
                        "(" | "." | "?." | "[" | ")" | "?" | "!" | "," | ";" | "{"
                    ) || next.kind == TokenKind::Ident
                });
            }
            continue;
        }
        match text {
            "<" => angle += 1,
            "(" | "[" => group += 1,
            ")" | "]" => {
                if group == 0 {
                    return false;
                }
                group -= 1;
            }
            ";" | "&&" | "||" | "=" | "=>" | "{" | "}" | "+" | "-" | "/" | ":" if group == 0 => {
                return false;
            }
            _ => {}
        }
    }
    false
}

/// Formatting state while emitting one document.
struct Emitter<'a> {
    src: &'a str,
    tokens: &'a [Token],
    options: &'a FormatOptions,
    layout: &'a Layout,
    /// Index of the first expression that has not started yet.
    next_frame: usize,
    /// Expressions the current token is part of, innermost last.
    open_frames: Vec<OpenFrame>,
    /// Number of line breaks emitted so far.
    line: u32,
    /// Line and column of the last value written behind an `=`.
    value_start: Option<(u32, i32)>,
    /// Column each open type argument list is indented from.
    angle_indents: Vec<i32>,
    /// Token that started the current line.
    line_start: Option<usize>,
    out: String,
    eol: &'static str,
    stack: Vec<Frame>,
    /// Line indents of the open `(`/`[` delimiters, newest last.
    paren_stack: Vec<ParenFrame>,
    /// Visual column of the current line.
    line_len: usize,
    /// Indent level of the line currently being written.
    cur_line_indent: i32,
    /// Indent column of every statement that started a line, keyed by its start byte, so a
    /// nested (brace-less) statement can indent relative to its parent statement.
    stmt_indent: std::collections::HashMap<usize, i32>,
    /// Layout of each query, keyed by the byte offset of its first `from`.
    queries: std::collections::HashMap<usize, QueryLayout>,
    /// Breaks before the value or a top-level fluent call in a long let clause.
    let_breaks: std::collections::HashMap<usize, i32>,
    /// Column where an aligned expression starts, for alignment of its continuation
    /// lines; keyed by the expression's start byte (see `Layout::expr_owner`).
    expr_align: std::collections::HashMap<usize, i32>,
    /// Indent of the line on which that expression starts.
    expr_indent: std::collections::HashMap<usize, i32>,
    /// Expression whose first token comes next, after an anchor (`=`, `return`, `=>`, ...).
    pending_align: Option<usize>,
    /// Column of the first entry of a base list, keyed by its colon's token index.
    base_align: std::collections::HashMap<usize, i32>,
    /// Base-list colon whose first entry starts at the next emitted token.
    pending_base: Option<usize>,
    /// Column that continuations of the current line grow from. Differs from its
    /// indentation once the line closes a delimiter that was opened on an earlier one.
    logical_column: i32,
    /// Visual column of the current line's indentation.
    cur_line_column: i32,
    /// Spaces used to align a query beyond the structural indentation.
    query_alignment: i32,
    /// Indent of the line that opened the most recently closed `(`/`]`.
    last_closed_paren_indent: Option<i32>,
    /// Indentation of the last emitted code line (directives excluded), in columns.
    last_code_indent: i32,
    /// Column of the last emitted code line's indentation (directives excluded).
    last_code_column: i32,
    /// Whether the last emitted code line continued a logical statement.
    continuation_active: bool,
    at_line_start: bool,
    seq: u32,
    /// For each opener, whether the group is chopped one element per line.
    group_chop: Vec<Option<bool>>,
    /// Elements of each group that have started on the current line.
    group_elems: Vec<usize>,
    /// For each opener, whether a per-line element limit wrapped the group (which also
    /// honours the `after_lpar`/`before_rpar` preferences).
    group_open_break: Vec<bool>,
    /// Whether the layout broke a line somewhere inside a delimiter.
    wrapped_inside: Vec<bool>,
    /// For each base-list colon, whether the list is chopped one entry per line.
    base_chop: Vec<Option<bool>>,
    /// For each base-list colon, whether the colon itself starts a continuation line.
    base_colon_break: Vec<bool>,
    /// For each declaration start, whether its declarators are chopped one per line.
    decl_chop: Vec<Option<bool>>,
    /// Extra spaces to insert before a token for tabular alignment (`int_align_*`).
    align_pad: Vec<i32>,
    /// Set when laying out an expression that stands elsewhere than its scratch code.
    anchor: Option<Anchor>,
}

/// Places a token at a column that does not follow from the text before it.
struct Anchor {
    token: usize,
    column: i32,
    /// Where the token starts in the output, once it is written.
    offset: usize,
}

#[derive(Clone, Copy, Default)]
struct QueryLayout {
    clause_indent: i32,
    operand_indent: i32,
    alignment: i32,
    chop: bool,
}

/// Kinds of tabular alignment slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Slot {
    /// The `{` of a property declaration.
    Brace,
    /// The `=` of an assignment.
    Assignment,
    /// The first binary operator of a line.
    Binary,
}

/// One line taking part in tabular alignment: its line number, the construct it belongs
/// to, and the `(token, column)` pairs to line up.
struct AlignItem {
    line: u32,
    block: usize,
    slots: Vec<(usize, i32)>,
}

#[derive(Clone, Copy, Debug)]
struct Frame {
    open_indent: i32,
    content_indent: i32,
    kind: BraceKind,
    case_indent: Option<i32>,
    seq: u32,
}

#[derive(Clone, Copy, Debug)]
struct ParenFrame {
    /// Indentation column of the line on which the delimiter was written.
    indent: i32,
    /// Visual column just after the delimiter.
    content_column: i32,
    /// Line the delimiter was written on.
    line: u32,
    kind: ParenKind,
    seq: u32,
}

/// An expression that has started but not ended yet.
#[derive(Clone, Copy, Debug)]
struct OpenFrame {
    start: usize,
    /// Token after the expression.
    end: usize,
    /// The delimiter the expression sits in.
    level: usize,
    anchor: BinaryAnchor,
    kind: FrameKind,
    broken: bool,
    /// Its first token started a line.
    starts_line: bool,
    /// The `:` branch of another conditional, on the line of that `:`.
    rung: bool,
    /// A chain starting with a parenthesised operand on its own element line.
    flush: bool,
    /// Column its continuation lines are indented from.
    base: i32,
    /// Column the operands of a chain are indented from.
    operands: i32,
    /// Column of its first token.
    column: i32,
    /// Line its first token was written on.
    line: u32,
}

/// Wrapping policy for a comma-separated list.
#[derive(Clone, Copy, Debug)]
struct GroupSpec {
    style: WrapStyle,
    max_on_line: Option<usize>,
    after_lpar: bool,
    before_rpar: bool,
    before_comma: bool,
    /// ReSharper keeps a simple single-line initializer/pattern inline even with
    /// `chop_always`; only chop it when it is multiline or does not fit.
    keeps_simple_inline: bool,
}

fn visual_width(text: &str, tab: usize) -> usize {
    text.chars().fold(0, |col, ch| {
        col + if ch == '\t' {
            tab - col % tab
        } else {
            ch.len_utf16()
        }
    })
}

impl<'a> Emitter<'a> {
    fn new(
        src: &'a str,
        tokens: &'a [Token],
        options: &'a FormatOptions,
        layout: &'a Layout,
    ) -> Self {
        Self {
            src,
            tokens,
            options,
            layout,
            next_frame: 0,
            open_frames: Vec::new(),
            line: 0,
            line_start: None,
            angle_indents: Vec::new(),
            value_start: None,
            eol: output_eol(src, options),
            out: String::with_capacity(src.len() + src.len() / 8),
            stack: Vec::new(),
            paren_stack: Vec::new(),
            seq: 0,
            line_len: 0,
            cur_line_indent: 0,
            stmt_indent: std::collections::HashMap::new(),
            queries: std::collections::HashMap::new(),
            let_breaks: std::collections::HashMap::new(),
            expr_align: std::collections::HashMap::new(),
            expr_indent: std::collections::HashMap::new(),
            pending_align: None,
            base_align: std::collections::HashMap::new(),
            pending_base: None,
            logical_column: 0,
            cur_line_column: 0,
            query_alignment: 0,
            last_closed_paren_indent: None,
            last_code_indent: 0,
            last_code_column: 0,
            continuation_active: false,
            at_line_start: true,
            group_chop: vec![None; tokens.len()],
            group_elems: vec![0; tokens.len()],
            group_open_break: vec![false; tokens.len()],
            wrapped_inside: vec![false; tokens.len()],
            base_chop: vec![None; tokens.len()],
            base_colon_break: vec![false; tokens.len()],
            decl_chop: vec![None; tokens.len()],
            align_pad: vec![0; tokens.len()],
            anchor: None,
        }
    }

    /// ReSharper's tabular alignment (`int_align_*`): extra spaces before tokens so that
    /// the slots of adjacent lines line up. A no-op unless configured.
    fn compute_alignment(&mut self) {
        if !self.options.int_align.any() {
            return;
        }
        let mut items: Vec<AlignItem> = Vec::new();
        for i in 0..self.tokens.len() {
            let token = &self.tokens[i];
            if token.is_trivia() {
                continue;
            }
            if i > 0 && token.gap.newlines == 0 {
                continue;
            }
            let align = &self.options.int_align;
            if align.fields && token.ast.decl_start == DeclKind::Field {
                if let Some(item) = self.declaration_align_item(i) {
                    items.push(item);
                }
            }
            if align.variables && token.ast.stmt_start == StmtKind::LocalDeclaration {
                if let Some(item) = self.declaration_align_item(i) {
                    items.push(item);
                }
            }
            if align.properties
                && matches!(
                    token.ast.decl_start,
                    DeclKind::Property | DeclKind::AutoProperty
                )
                && let Some(item) = self.single_slot_item(i, Slot::Brace)
            {
                items.push(item);
            }
            if align.assignments
                && token.ast.stmt_start == StmtKind::Expression
                && let Some(item) = self.single_slot_item(i, Slot::Assignment)
            {
                items.push(item);
            }
            if align.binary_expressions
                && let Some(item) = self.single_slot_item(i, Slot::Binary)
            {
                items.push(item);
            }
        }
        self.apply_alignment(items);
    }

    /// Alignment slots of a field or local declaration that starts at `i`: the declared
    /// name and the `=`. Declarations that do not fit on one line are skipped.
    fn declaration_align_item(&self, i: usize) -> Option<AlignItem> {
        let line = self.tokens[i].line;
        let mut end = i;
        let mut name = None;
        let mut equals = None;
        let mut depth = 0i32;
        while end < self.tokens.len() {
            let token = &self.tokens[end];
            if end > i && token.line != line {
                return None;
            }
            let text = token.text(self.src);
            match text {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => depth -= 1,
                ";" | "," if depth <= 0 => break,
                "=" if depth <= 0 && equals.is_none() => equals = Some(end),
                _ => {
                    if depth <= 0 && token.kind == TokenKind::Ident && equals.is_none() {
                        name = Some(end);
                    }
                }
            }
            end += 1;
        }
        let name = name?;
        let columns = self.line_columns(i, end);
        let mut slots = Vec::new();
        for (token_index, column) in columns {
            if token_index == name || Some(token_index) == equals {
                slots.push((token_index, column));
            }
        }
        Some(AlignItem {
            line,
            block: self.layout.enclosing_open[i],
            slots,
        })
    }

    /// Alignment slot `slot` of the first line of the construct starting at `i`.
    fn single_slot_item(&self, i: usize, slot: Slot) -> Option<AlignItem> {
        let line = self.tokens[i].line;
        let mut end = i;
        let mut target = None;
        let mut depth = 0i32;
        while end < self.tokens.len() {
            let token = &self.tokens[end];
            if end > i && token.line != line {
                return None;
            }
            let text = token.text(self.src);
            match text {
                "(" | "[" => depth += 1,
                ")" | "]" => depth -= 1,
                _ => {}
            }
            if target.is_none() {
                match slot {
                    Slot::Brace => {
                        if text == "{" {
                            target = Some(end);
                        }
                    }
                    Slot::Assignment => {
                        if text == "=" && depth == 0 && token.ast.operator != OperatorKind::None {
                            target = Some(end);
                        }
                    }
                    Slot::Binary => {
                        // Assignments are not binary expressions for ReSharper.
                        let assigned = matches!(
                            text,
                            "=" | "+="
                                | "-="
                                | "*="
                                | "/="
                                | "%="
                                | "&="
                                | "|="
                                | "^="
                                | "<<="
                                | ">>="
                                | "??="
                        );
                        if token.ast.operator == OperatorKind::Binary && !assigned {
                            target = Some(end);
                        }
                    }
                }
            }
            if end > i && matches!(text, ";" | "{" | "}") {
                break;
            }
            end += 1;
        }
        let target = target?;
        let column = self
            .line_columns(i, target + 1)
            .into_iter()
            .find(|(index, _)| *index == target)
            .map(|(_, column)| column)?;
        Some(AlignItem {
            line,
            block: self.layout.enclosing_open[i],
            slots: vec![(target, column)],
        })
    }

    /// Column (relative to the line start) of every token in `from..to`.
    fn line_columns(&self, from: usize, to: usize) -> Vec<(usize, i32)> {
        let mut columns = Vec::with_capacity(to.saturating_sub(from));
        let mut column: i32 = 0;
        for j in from..to {
            if j > from && self.layout.space_before[j] {
                column += 1;
            }
            columns.push((j, column));
            column +=
                i32::try_from(self.tokens[j].text(self.src).chars().count()).unwrap_or(i32::MAX);
        }
        columns
    }

    /// Pad the slots of runs of adjacent lines so that they line up.
    fn apply_alignment(&mut self, mut items: Vec<AlignItem>) {
        items.sort_by_key(|item| (item.block, item.line));
        let mut start = 0;
        while start < items.len() {
            let mut end = start + 1;
            while end < items.len()
                && items[end].block == items[start].block
                && items[end].line == items[end - 1].line + 1
                && items[end].slots.len() == items[start].slots.len()
            {
                end += 1;
            }
            if end - start >= 2 {
                // Each slot is aligned after the pads of the earlier slots, so the padding
                // accumulates within the line.
                let count = end - start;
                let mut cumulative = vec![0i32; count];
                for slot in 0..items[start].slots.len() {
                    let target = (0..count)
                        .map(|index| items[start + index].slots[slot].1 + cumulative[index])
                        .max()
                        .unwrap_or(0);
                    for index in 0..count {
                        let (token, column) = items[start + index].slots[slot];
                        let column = column + cumulative[index];
                        let pad = target - column;
                        if pad > 0 {
                            self.align_pad[token] += pad;
                            cumulative[index] += pad;
                        }
                    }
                }
            }
            start = end;
        }
    }

    fn run(&mut self) {
        self.compute_alignment();
        for i in 0..self.tokens.len() {
            self.emit_token(i);
        }
    }

    fn emit_token(&mut self, i: usize) {
        let token = &self.tokens[i];
        let text = token.text(self.src);
        while self.open_frames.last().is_some_and(|frame| frame.end <= i) {
            self.open_frames.pop();
        }
        let is_close = text == "}";
        let inline_close = is_close && self.layout.inline_close(i);
        let popped = if is_close && !inline_close {
            self.stack.pop()
        } else {
            None
        };

        if let QueryToken::LetValue { owner, end } = token.ast.query_token {
            self.wrap_let_value(i, owner, end);
        }
        let mut newlines = if i == 0 { 0 } else { self.newlines_before(i) };
        if let QueryToken::From { end, multiline } = token.ast.query_token {
            let (chop, break_before) = self.query_placement(i, end, multiline);
            self.queries.insert(
                token.start,
                QueryLayout {
                    chop,
                    ..QueryLayout::default()
                },
            );
            if i > 0 && break_before {
                newlines = newlines.max(1);
            }
        }
        let binary_wrap = i > 0
            && self.options.wrap.enabled
            && self.options.wrap.chained_binary_expressions == WrapStyle::ChopIfLong
            && if self.options.wrap.before_binary_opsign {
                self.layout.expressions.multiline_binary[i]
            } else {
                self.layout.expressions.multiline_binary[i - 1]
            };
        let wrapped =
            newlines == 0 && i > 0 && !self.at_line_start && (binary_wrap || self.should_wrap(i));
        if wrapped {
            newlines = 1;
        }
        let mut closed_earlier_line = false;
        let closing_paren_indent = if matches!(text, ")" | "]") {
            let open = self.layout.match_close[i];
            let header = text == ")"
                && open != usize::MAX
                && (self.tokens[open].ast.paren == ParenKind::For
                    || expr::is_statement_header(self.src, self.tokens, open));
            let tuple_type = open != usize::MAX && self.tokens[open].ast.tuple_type;
            let frame = self.paren_stack.pop();
            if let Some(frame) = frame
                && frame.line != self.line
            {
                // What follows the closer continues the line that opened the delimiter.
                self.logical_column = if tuple_type {
                    frame.indent + self.indent_unit_columns()
                } else {
                    frame.indent
                };
                closed_earlier_line = true;
            }
            self.last_closed_paren_indent = frame.map(|frame| frame.indent);
            frame.map(|frame| {
                if header {
                    // The header of a statement closes below its opening parenthesis.
                    frame.content_column - 1
                } else if tuple_type {
                    frame.indent + self.indent_unit_columns()
                } else {
                    frame.indent
                }
            })
        } else {
            None
        };
        let indent = self.line_indent(i, newlines, popped, wrapped, closing_paren_indent);

        // The token that opens an aligned expression: where it lands is only known after
        // the line break and indentation are written.
        let pending_align = self.pending_align.take();
        if newlines == 0
            && let Some(colon) = self.pending_base.take()
        {
            let space = i > 0 && !self.at_line_start && self.should_space(i);
            let column =
                i32::try_from(self.line_len).unwrap_or(i32::MAX) + if space { 1 } else { 0 };
            self.base_align.insert(colon, column);
        }

        // Blank lines between the lines of an expression in a hole are dropped.
        if self.anchor.is_some() && self.stack.len() == 1 {
            newlines = newlines.min(1);
        }

        if i > 0 {
            if newlines > 0 {
                for _ in 0..newlines {
                    self.out.push_str(self.eol);
                }
                self.line += newlines;
                self.at_line_start = true;
            } else if !self.at_line_start {
                let space = self.should_space(i);
                let pad = self.align_pad.get(i).copied().unwrap_or(0);
                if space || pad > 0 {
                    self.out.push(' ');
                    self.line_len += 1;
                }
                for _ in 0..pad {
                    self.out.push(' ');
                    self.line_len += 1;
                }
            }
        }

        if newlines > 0 || i == 0 {
            if token.kind != TokenKind::Directive {
                self.line_start = Some(i);
            }
            let code_column = indent;
            let alignment = match token.ast.query_token {
                QueryToken::Clause(start)
                | QueryToken::Into(start)
                | QueryToken::Operand(start)
                | QueryToken::LetValue { owner: start, .. }
                | QueryToken::Direction(start) => {
                    self.queries.get(&start).map_or(0, |query| query.alignment)
                }
                _ => 0,
            };
            self.write_indent(indent, alignment);
            if !closed_earlier_line && token.kind != TokenKind::Directive {
                self.logical_column = indent;
            }
            if token.kind == TokenKind::Directive {
                // Directives are emitted at column zero but must not disturb the alignment
                // used by the following code line.
                self.cur_line_column = self.last_code_column;
                self.cur_line_indent = self.last_code_indent / self.indent_unit_columns().max(1);
            } else {
                self.last_code_indent = code_column;
                self.last_code_column = code_column;
                self.continuation_active = wrapped
                    || self.is_continuation(i)
                    || (newlines > 0 && self.continuation_active);
                if token.ast.stmt_start != StmtKind::None {
                    self.stmt_indent.insert(token.start, code_column);
                }
            }
        }

        match token.ast.query_token {
            QueryToken::From { .. } => {
                let step = self.wrap_columns();
                if let Some(query) = self.queries.get_mut(&token.start) {
                    query.clause_indent = if self.options.align.linq_query {
                        i32::try_from(self.line_len).unwrap_or(i32::MAX)
                    } else if newlines > 0 {
                        self.cur_line_column
                    } else {
                        self.cur_line_column + step
                    };
                    if self.options.align.linq_query {
                        query.alignment =
                            query.clause_indent - self.cur_line_column + self.query_alignment;
                    }
                    query.operand_indent = query.clause_indent + step;
                }
            }
            QueryToken::Clause(start) | QueryToken::Into(start) => {
                let step = self.wrap_columns();
                if let Some(query) = self.queries.get_mut(&start) {
                    query.operand_indent = self.cur_line_column + step;
                }
            }
            _ => {}
        }

        if let Some(anchor) = &mut self.anchor
            && anchor.token == i
        {
            self.line_len = usize::try_from(anchor.column).unwrap_or(0);
            anchor.offset = self.out.len();
        }

        if let Some(owner) = pending_align {
            let column = if newlines > 0 {
                self.cur_line_column
            } else {
                i32::try_from(self.line_len).unwrap_or(i32::MAX)
            };
            self.expr_align.insert(owner, column);
            self.expr_indent.insert(owner, self.cur_line_column);
        }

        self.open_expression_frames(i, newlines > 0);
        if i > 0 && self.tokens[i - 1].text(self.src) == "=" {
            let column = i32::try_from(self.line_len).unwrap_or(i32::MAX);
            self.value_start = Some((self.line, column));
        }

        if text == ":" && token.ast.colon == ColonKind::BaseList {
            self.pending_base = Some(i);
        }
        // Continuation alignment anchors at the start of the *innermost* expression;
        // `Layout::expr_owner` decides which one that is for every token.
        if anchors_expression(token, self.src)
            && let Some(owner) = self.expression_owner(i)
        {
            self.pending_align = Some(owner);
        }

        let raw = token.text(self.src);
        let reindented;
        let text = if token.kind == TokenKind::String && raw.contains('\n') {
            reindented = lay_out_holes(
                self.reindent_raw_string(raw).as_deref().unwrap_or(raw),
                self.written_line_indent(),
                i32::try_from(self.line_len).unwrap_or(i32::MAX),
                self.options,
            );
            reindented.as_str()
        } else if token.kind == TokenKind::BlockComment && raw.contains('\n') {
            reindented = self.reindent_block_comment(token);
            reindented.as_str()
        } else {
            raw
        };
        self.out.push_str(text);
        self.update_position(text);
        self.at_line_start = false;

        if matches!(text, "(" | "[" | "{") {
            self.decide_chop(i);
        }
        if text == ":" && token.ast.colon == ColonKind::BaseList {
            // The colon starts its own line, whether the break came from the formatter or
            // from the source layout.
            self.base_colon_break[i] = newlines > 0;
            self.base_chop[i] = Some(self.decide_base_chop(i));
        } else if text == "," && token.ast.comma == CommaKind::VariableDeclaration {
            let owner = self.layout.decl_owner[i];
            if owner != usize::MAX && self.decl_chop[owner].is_none() {
                self.decl_chop[owner] = Some(self.decide_decl_chop(i));
            }
        }
        self.update_group_counts(i, newlines);

        if text == ":" && token.ast.colon == ColonKind::SwitchLabel {
            let labels = self.extra_columns(self.options.indent_switch_labels);
            let contents = self.extra_columns(self.options.indent_case_contents);
            if let Some(frame) = self.stack.last_mut() {
                frame.case_indent = Some(frame.open_indent + labels + contents);
            }
        }

        if text == "{" && !self.layout.brace_inline[i] {
            let open_indent = self.cur_line_column;
            let unit = self.indent_unit_columns();
            let unit = if token.ast.brace == BraceKind::NamespaceBody
                && !self.options.indent.inside_namespace
            {
                0
            } else {
                unit
            };
            self.seq += 1;
            self.stack.push(Frame {
                open_indent,
                content_indent: open_indent + unit,
                kind: token.ast.brace,
                case_indent: None,
                seq: self.seq,
            });
        }

        if self.layout.generic_open[i] {
            self.angle_indents.push(self.effective_indent(i));
        } else if self.layout.generic_close[i] {
            let open = self.angle_indents.len().saturating_sub(text.len());
            self.angle_indents.truncate(open);
        }
        if matches!(text, "(" | "[" | "?[") {
            let base = self.effective_indent(i);
            let lambda_body_call = (token.ast.paren == ParenKind::ArgumentList
                || token.ast.bracket == BracketKind::ElementAccess)
                && self.opens_in_lambda_body(i, base);
            let nested = self.closes_below_outer(i);
            self.seq += 1;
            let list = self.separators_broken(i) || self.parameters_expanded(i);
            self.paren_stack.push(ParenFrame {
                indent: base
                    + if lambda_body_call || nested || self.heads_broken_lambda(i) {
                        self.wrap_columns()
                    } else {
                        0
                    },
                content_column: i32::try_from(self.line_len).unwrap_or(i32::MAX),
                line: self.line,
                kind: token.ast.paren,
                seq: self.seq,
            });
            if list && let Some(paren) = self.paren_stack.last() {
                // What the first line of a broken list opens is indented past its elements.
                let base = paren.indent;
                self.open_frames.push(OpenFrame {
                    start: i + 1,
                    end: self.layout.match_close[i],
                    level: i,
                    kind: FrameKind::List,
                    anchor: BinaryAnchor::Start,
                    broken: true,
                    starts_line: false,
                    rung: false,
                    flush: false,
                    base,
                    operands: base,
                    column: paren.content_column,
                    line: self.line,
                });
            }
        }
    }

    /// Whether the call opened at `open` is broken behind one of its commas.
    fn separators_broken(&self, open: usize) -> bool {
        let close = self.layout.match_close[open];
        close != usize::MAX
            && matches!(
                self.tokens[open].ast.paren,
                ParenKind::ArgumentList | ParenKind::AttributeArguments
            )
            && (open + 1..close).any(|j| {
                self.tokens[j].text(self.src) == ","
                    && self.layout.enclosing_open[j] == open
                    && !self.layout.inside_generics[j]
                    && (self.group_chop[open] == Some(true)
                        || self
                            .next_code(j)
                            .is_some_and(|next| self.tokens[next].gap.newlines > 0))
            })
    }

    /// Whether the parameter list opened at `open` has an attribute section that spans lines.
    /// Its parameter moves below it.
    fn parameters_expanded(&self, open: usize) -> bool {
        let close = self.layout.match_close[open];
        close != usize::MAX
            && is_parameter_list(&self.tokens[open].ast)
            && (open + 1..close).any(|j| {
                self.layout.enclosing_open[j] == open
                    && self.tokens[j].ast.bracket == BracketKind::Attribute
                    && self.tokens[j].text(self.src) == "["
                    && self.layout.match_close[j] != usize::MAX
                    && self.attribute_section_multiline(self.layout.match_close[j])
            })
    }

    /// Whether the `]` at `close` ends an attribute section of a parameter, and if so whether
    /// any section of that parameter spans lines.
    fn parameter_sections(&self, close: usize) -> Option<bool> {
        let open = self.layout.match_close[close];
        if self.tokens[close].ast.bracket != BracketKind::Attribute || open == usize::MAX {
            return None;
        }
        let list = self.layout.enclosing_open[open];
        if list == usize::MAX || !is_parameter_list(&self.tokens[list].ast) {
            return None;
        }
        let mut section = self.attribute_run_start(close);
        while self.tokens[section].text(self.src) == "["
            && self.tokens[section].ast.bracket == BracketKind::Attribute
            && self.layout.match_close[section] != usize::MAX
        {
            let end = self.layout.match_close[section];
            if self.attribute_section_multiline(end) {
                return Some(true);
            }
            section = self.next_code(end)?;
        }
        Some(false)
    }

    /// Whether the closer of the delimiter at `open` sits on a line of its own.
    fn closes_below(&self, open: usize) -> bool {
        let close = self.layout.match_close[open];
        close != usize::MAX
            && (self.tokens[close].gap.newlines > 0
                || (self.group_chop[open] == Some(true)
                    && self.group_spec(open).is_some_and(|spec| spec.before_rpar)))
    }

    /// Whether the parenthesis at `i` and the call around it, opened on the same line, both
    /// close on lines of their own. The inner one is indented past the outer one then.
    fn closes_below_outer(&self, i: usize) -> bool {
        let outer = self.layout.enclosing_open[i];
        outer != usize::MAX
            && self.tokens[outer].ast.paren == ParenKind::ArgumentList
            && self.paren_stack.last().is_some_and(|paren| {
                paren.line == self.line && self.effective_indent(i) == paren.indent
            })
            && self.closes_below(outer)
            && self.closes_below(i)
    }

    /// Whether the `(` at `i` opens the parameters of a lambda whose expression body starts
    /// on the next line.
    fn heads_broken_lambda(&self, i: usize) -> bool {
        let close = self.layout.match_close[i];
        self.tokens[i].ast.lambda_parameter_list
            && close != usize::MAX
            && self.tokens.get(close + 2).is_some_and(|body| {
                self.tokens[close + 1].text(self.src) == "=>"
                    && body.gap.newlines > 0
                    && !matches!(body.text(self.src), "{" | "[")
            })
    }

    /// Whether the call whose `(` is at `i` is the body of a lambda that starts behind the
    /// parenthesis of another call on the same line. `base` is the indent both share.
    fn opens_in_lambda_body(&self, i: usize, base: i32) -> bool {
        let mut parent = self.layout.enclosing_open[i];
        let mut frames = self.paren_stack.iter().rev();
        let mut inner = i;
        while parent != usize::MAX {
            let Some(frame) = frames.next() else {
                return false;
            };
            if frame.indent != base {
                return false;
            }
            let in_lambda = (parent + 1..inner).any(|j| {
                self.layout.enclosing_open[j] == parent && self.tokens[j].text(self.src) == "=>"
            });
            match self.tokens[parent].ast.paren {
                ParenKind::ArgumentList => return in_lambda,
                // Grouping parentheses around the body are part of it.
                ParenKind::Parenthesized | ParenKind::Cast if !in_lambda => {}
                _ => return false,
            }
            inner = parent;
            parent = self.layout.enclosing_open[parent];
        }
        false
    }

    /// Column the continuation lines of a construct starting at token `i`, which is about to
    /// be or was just written, are indented from.
    fn effective_indent(&self, i: usize) -> i32 {
        for frame in self.open_frames.iter().rev() {
            if frame.kind == FrameKind::Tuple && frame.start == i {
                // The parenthesis of a tuple is not part of its content.
                continue;
            }
            if frame.kind == FrameKind::Chain {
                // The arguments of a call belong to its chain, wherever the chain started.
                if frame.level == self.layout.enclosing_open[i]
                    || (frame.broken && frame.line == self.line)
                {
                    return frame.operands;
                }
                continue;
            }
            if frame.line != self.line {
                break;
            }
            match frame.kind {
                FrameKind::Header => return frame.column,
                FrameKind::Binary if frame.broken => return frame.column,
                FrameKind::Tuple if frame.broken => return frame.base + self.wrap_columns(),
                FrameKind::List => return frame.base + self.wrap_columns(),
                _ => {}
            }
        }
        // A constraint clause is indented from its declaration, and so is what follows it.
        if self
            .line_start
            .is_some_and(|start| token_kind_is_where_clause(self.tokens, self.src, start))
            && !self.tokens[i].ast.has(flags::CONSTRAINT)
        {
            return self.stack.last().map_or(0, |frame| frame.content_indent);
        }
        self.logical_column
    }

    /// Column of the dots of a broken call chain.
    fn chain_indent(&self, frame: &OpenFrame) -> i32 {
        // ReSharper keeps `(await X())` and the dots below it flush inside a list.
        if frame.flush {
            frame.base
        } else {
            frame.base + self.wrap_columns()
        }
    }

    /// Column of a `?` or `:` that starts a line.
    fn conditional_indent(&self, frame: &OpenFrame) -> i32 {
        // In a ladder that keeps each `?` next to its condition, every `:` lines up with the
        // first one, or with the ladder itself when that starts a line.
        if !frame.broken && (frame.starts_line || frame.rung) {
            frame.base
        } else {
            frame.base + self.wrap_columns()
        }
    }

    /// Whether the conditional `start..end` is an argument on the line of its call, whose `)`
    /// is on a line of its own, and its condition is broken at an `is`.
    fn tests_broken_pattern(&self, start: usize, end: usize) -> bool {
        let level = self.layout.enclosing_open[start];
        level != usize::MAX
            && self.tokens[level].ast.paren == ParenKind::ArgumentList
            && self
                .paren_stack
                .last()
                .is_some_and(|paren| paren.line == self.line)
            && self.closes_below(level)
            && (start + 1..end)
                .take_while(|&j| self.layout.expressions.conditional[j].is_none())
                .any(|j| {
                    self.layout.enclosing_open[j] == level
                        && self.tokens[j].gap.newlines > 0
                        && (self.tokens[j].text(self.src) == "is"
                            || matches!(self.tokens[j - 1].text(self.src), "is" | "not"))
                })
    }

    /// The one-line initializer of the `new` at `i`, if it is written below its type.
    fn initializer_below(&self, i: usize) -> Option<usize> {
        if self.tokens[i].text(self.src) != "new" {
            return None;
        }
        let level = self.layout.enclosing_open[i];
        let mut j = i + 1;
        while j < self.tokens.len() {
            let token = &self.tokens[j];
            match token.text(self.src) {
                "(" | "[" if self.layout.match_close[j] != usize::MAX => {
                    j = self.layout.match_close[j] + 1;
                    continue;
                }
                "{" => {
                    let below = token.ast.brace == BraceKind::Initializer
                        && self.layout.brace_inline[j]
                        && self.layout.match_close[j] != usize::MAX
                        && (token.gap.newlines > 0 || self.layout.moved_brace[j]);
                    return below.then_some(j);
                }
                "." | "::" | "?" | "<" | ">" | ">>" | ">>>" => {}
                _ if self.layout.inside_generics[j]
                    || matches!(token.kind, TokenKind::Ident | TokenKind::Keyword) => {}
                _ => return None,
            }
            if self.layout.enclosing_open[j] != level {
                return None;
            }
            j += 1;
        }
        None
    }

    /// Record the expressions that start at token `i`, which is about to be written.
    fn open_expression_frames(&mut self, i: usize, starts_line: bool) {
        let layout = self.layout;
        while let Some(frame) = layout.expressions.frames.get(self.next_frame) {
            if frame.start > i {
                break;
            }
            self.next_frame += 1;
            let prev = self.prev_code(i);
            let prev_colon = prev.map_or(ColonKind::None, |prev| self.tokens[prev].ast.colon);
            // `name:` in front of an argument does not count.
            let starts_line = starts_line
                || (prev_colon == ColonKind::NamedArgument
                    && prev
                        .and_then(|colon| self.prev_code(colon))
                        .is_some_and(|name| self.line_start == Some(name)));
            let base = self.effective_indent(i);
            if frame.kind == FrameKind::Conditional
                && frame.broken
                && !starts_line
                && self.tests_broken_pattern(frame.start, frame.end)
            {
                // ReSharper indents such a conditional past the `)` that closes below it.
                self.open_frames.push(OpenFrame {
                    start: frame.start,
                    end: frame.end,
                    level: self.layout.enclosing_open[i],
                    kind: FrameKind::List,
                    anchor: BinaryAnchor::Start,
                    broken: true,
                    starts_line: false,
                    rung: false,
                    flush: false,
                    base,
                    operands: base,
                    column: i32::try_from(self.line_len).unwrap_or(i32::MAX),
                    line: self.line,
                });
            }
            let base = self.effective_indent(i);
            let mut open = OpenFrame {
                start: frame.start,
                end: frame.end,
                level: self.layout.enclosing_open[i],
                kind: frame.kind,
                anchor: frame.anchor,
                broken: frame.broken,
                starts_line,
                rung: prev_colon == ColonKind::Ternary && self.line_start == prev,
                flush: (starts_line
                    || prev.is_some_and(|prev| match self.tokens[prev].text(self.src) {
                        ".." => self.line_start == Some(prev),
                        "in" => true,
                        _ => false,
                    }))
                    && self.tokens[i].text(self.src) == "("
                    && prev.is_some_and(|prev| {
                        matches!(
                            self.tokens[prev].text(self.src),
                            "(" | "[" | "," | ".." | "in"
                        )
                    }),
                base,
                operands: base,
                column: i32::try_from(self.line_len).unwrap_or(i32::MAX),
                line: self.line,
            };
            if open.kind == FrameKind::Chain && open.broken {
                open.operands = self.chain_indent(&open);
            }
            if open.kind == FrameKind::Binary && open.anchor != BinaryAnchor::Start {
                let enclosing = self
                    .open_frames
                    .last()
                    .filter(|outer| outer.kind == FrameKind::Binary && outer.level == open.level);
                open.column = match (open.anchor, enclosing) {
                    (BinaryAnchor::Enclosing, Some(outer)) => outer.column,
                    (BinaryAnchor::Outer, Some(outer)) if outer.broken => outer.column,
                    (BinaryAnchor::Outer, Some(outer)) => outer.base + self.wrap_columns(),
                    _ => base + self.wrap_columns(),
                };
            }
            self.open_frames.push(open);
        }
        if let Some(brace) = self.initializer_below(i) {
            // An initializer on a line of its own continues its `new` like a call chain.
            let base = self.effective_indent(i);
            self.open_frames.push(OpenFrame {
                start: i,
                end: self.layout.match_close[brace] + 1,
                level: self.layout.enclosing_open[i],
                kind: FrameKind::Chain,
                anchor: BinaryAnchor::Start,
                broken: true,
                starts_line,
                rung: false,
                flush: false,
                base,
                operands: base + self.wrap_columns(),
                column: i32::try_from(self.line_len).unwrap_or(i32::MAX),
                line: self.line,
            });
        }
        // The first operator of a binary chain carries the lines below it.
        for frame in self.open_frames.iter_mut().rev() {
            if frame.anchor == BinaryAnchor::Operator(i) {
                frame.column = i32::try_from(self.line_len).unwrap_or(i32::MAX);
                break;
            }
        }
        // A dot that starts a line carries the operands after it.
        if starts_line
            && matches!(self.tokens[i].text(self.src), "." | "?." | "?[" | "with")
            && let Some(frame) = self.open_frames.last_mut()
            && frame.kind == FrameKind::Chain
        {
            frame.operands = self.cur_line_column;
        }
    }

    /// Innermost open expression of `kind`.
    fn open_frame(&self, kind: FrameKind) -> Option<&OpenFrame> {
        self.open_frames
            .iter()
            .rev()
            .find(|frame| frame.kind == kind)
    }

    /// Re-indent a multi-line raw string so its content aligns with the opening quotes.
    ///
    /// The closing delimiter defines how much indentation is stripped from the value, so
    /// shifting every line by the same amount preserves the string exactly.
    fn reindent_raw_string(&self, text: &str) -> Option<String> {
        let literal = text.trim_start_matches('$');
        if !literal.starts_with("\"\"\"") {
            return None;
        }
        let indent = match self.options.indent.raw_literal_string {
            AlignIndentStyle::DoNotChange => return None,
            AlignIndentStyle::Indent => self.indent_columns(
                (self.last_code_indent + self.indent_unit_columns()).max(0) as usize,
            ),
            AlignIndentStyle::Align => {
                let base = (self.cur_line_column - self.query_alignment).max(0) as usize;
                // ReSharper counts UTF-16 code units and expands tabs at tab stops.
                // The current physical line can start inside a preceding literal.
                let line = self.out.rsplit(['\r', '\n']).next().unwrap_or_default();
                let tab = self.options.tab_width.max(1);
                let column = visual_width(line, tab);
                let target = column + (text.len() - literal.len());
                self.indent_columns(base.min(target)) + &" ".repeat(target.saturating_sub(base))
            }
        };
        crate::raw_string::with_indent(text, &indent)
    }

    /// Indentation of the last line of the output, which may start inside a string literal.
    fn written_line_indent(&self) -> i32 {
        let start = self.out.rfind('\n').map_or(0, |pos| pos + 1);
        split_margin(&self.out[start..], self.options).0
    }

    /// A multi-line block comment moves as a whole with the line it starts on.
    fn reindent_block_comment(&self, token: &Token) -> String {
        let text = token.text(self.src);
        if !text.ends_with("*/") {
            // Unterminated: the rest of the file is not known to be a comment.
            return text.to_owned();
        }
        let line_start = self.src[..token.start]
            .rfind(['\n', '\r'])
            .map_or(0, |pos| pos + 1);
        let (written, _) = self.split_margin(&self.src[line_start..]);
        let shift = self.cur_line_column - written;

        let mut out = String::with_capacity(text.len());
        for (index, line) in text.split_inclusive('\n').enumerate() {
            let content = line.trim_end_matches(['\n', '\r']);
            let terminator = &line[content.len()..];
            let content = content.trim_end();
            if index == 0 {
                out.push_str(content);
            } else if !content.is_empty() {
                let (margin, content) = self.split_margin(content);
                let columns = usize::try_from(margin + shift).unwrap_or(0);
                out.push_str(&self.indent_columns(columns));
                out.push_str(content);
            }
            out.push_str(terminator);
        }
        out
    }

    fn split_margin<'t>(&self, line: &'t str) -> (i32, &'t str) {
        split_margin(line, self.options)
    }

    fn indent_columns(&self, columns: usize) -> String {
        indent_columns(self.options, columns)
    }

    fn write_indent(&mut self, columns: i32, alignment: i32) {
        self.query_alignment = alignment.clamp(0, columns.max(0));
        let columns = columns.max(0) as usize;
        let pad = self.indent_columns(columns - self.query_alignment as usize);
        self.out.push_str(&pad);
        self.out
            .extend(std::iter::repeat_n(' ', self.query_alignment as usize));
        self.line_len = columns;
        let unit = self.indent_unit_columns().max(1) as usize;
        self.cur_line_indent = i32::try_from(columns / unit).unwrap_or(i32::MAX);
        self.cur_line_column = columns as i32;
    }

    fn update_position(&mut self, text: &str) {
        if let Some(pos) = text.rfind('\n') {
            let tail = &text[pos + 1..];
            self.line_len = tail.chars().count();
            self.at_line_start = tail.is_empty();
        } else if let Some(pos) = text.rfind('\r') {
            let tail = &text[pos + 1..];
            self.line_len = tail.chars().count();
            self.at_line_start = tail.is_empty();
        } else {
            self.line_len += text.chars().count();
        }
    }

    /// Whether the emitter is currently between declarations (file, type, namespace or
    /// enum body) rather than inside a method or statement block.
    fn in_declaration_body(&self) -> bool {
        matches!(
            self.stack.last().map(|frame| frame.kind),
            None | Some(BraceKind::TypeBody | BraceKind::NamespaceBody | BraceKind::EnumBody)
        )
    }

    /// Maximum number of blank lines allowed before token `i`. ReSharper keeps at most
    /// `keep_blank_lines_in_declarations` blank lines between type members and
    /// `keep_blank_lines_in_code` inside method bodies, but always removes blank lines
    /// directly next to a block brace unless `remove_blank_lines_near_braces_*` is off.
    fn blank_max_blanks(&self, i: usize) -> u32 {
        let prev = &self.tokens[i - 1];
        let pt = prev.text(self.src);
        let ct = self.tokens[i].text(self.src);
        let blank_lines = &self.options.blank_lines;
        let in_decl = self.in_declaration_body();
        let keep = if in_decl {
            blank_lines.keep_in_declarations
        } else {
            blank_lines.keep_in_code
        };
        let remove = if in_decl {
            blank_lines.remove_near_braces_in_declarations
        } else {
            blank_lines.remove_near_braces_in_code
        };
        // Blank lines between consecutive using directives are always removed.
        if self.tokens[i].ast.using_start
            && self
                .prev_code(i)
                .is_some_and(|prev| self.tokens[prev].ast.using_directive)
        {
            return 0;
        }
        // Neither do the lines of a documentation comment.
        if pt.starts_with("///") && !pt.starts_with("////") && ct.starts_with("///") {
            return 0;
        }
        // Nor is anything left between `extern alias` and the usings.
        if self.tokens[i].ast.using_start
            && self
                .prev_code(i)
                .is_some_and(|prev| self.tokens[prev].ast.extern_alias_end)
        {
            return 0;
        }
        // Parenthesised lists, array-rank and element-access brackets and generic
        // argument lists never contain blank lines in ReSharper's output.
        if self.inside_element_list(i) {
            return 0;
        }
        // A blank line directly inside a brace-like delimiter is removed unless the
        // matching `remove_blank_lines_near_braces_*` option is off. Collection
        // expressions and list patterns count as braces here; blank lines between their
        // elements are kept.
        if remove && matches!(pt, "{" | "[") {
            return 0;
        }
        if remove && matches!(ct, "}" | "]") {
            return 0;
        }
        keep as u32
    }

    /// Whether token `i` sits inside a parenthesised, bracketed or generic element list
    /// rather than inside a brace-delimited block.
    fn inside_element_list(&self, i: usize) -> bool {
        if self.layout.inside_generics[i] {
            return true;
        }
        let open = self.layout.enclosing_open[i];
        if open == usize::MAX {
            return false;
        }
        match self.tokens[open].text(self.src) {
            "(" => true,
            "[" => !matches!(
                self.tokens[open].ast.bracket,
                BracketKind::CollectionExpression | BracketKind::ListPattern
            ),
            _ => false,
        }
    }

    /// Maximum line breaks (blank lines plus the mandatory one) before token `i`.
    fn blank_cap_at(&self, i: usize) -> u32 {
        self.blank_max_blanks(i) + 1
    }

    /// Width of one indentation level in columns.
    fn indent_unit_columns(&self) -> i32 {
        let unit = match self.options.indent_unit() {
            IndentUnit::Spaces(size) => size.max(1),
            IndentUnit::Tabs => self.options.tab_width.max(1),
        };
        i32::try_from(unit).unwrap_or(i32::MAX)
    }

    /// Extra columns for an on/off indentation flag.
    fn extra_columns(&self, enabled: bool) -> i32 {
        if enabled {
            self.indent_unit_columns()
        } else {
            0
        }
    }

    /// Indentation (in columns) for a token that starts a line.
    fn line_indent(
        &self,
        i: usize,
        newlines: u32,
        popped: Option<Frame>,
        wrapped: bool,
        closing_paren_indent: Option<i32>,
    ) -> i32 {
        let unit = self.indent_unit_columns();
        let token = &self.tokens[i];
        if token.kind == TokenKind::Directive {
            // `indent_preprocessor_if` / `_region` / `_other` choose between column zero,
            // the surrounding code indent, one level less, or the author's column.
            let text = token.text(self.src);
            let indent = &self.options.indent;
            let name = directive_name(text);
            let setting = if matches!(name, "region" | "endregion") {
                indent.preprocessor_region
            } else if matches!(name, "if" | "elif" | "else" | "endif") {
                indent.preprocessor_if
            } else {
                indent.preprocessor_other
            };
            let code = self.stack.last().map_or(0, |frame| frame.content_indent);
            return match setting {
                SpecialIndent::NoIndent => 0,
                SpecialIndent::UsualIndent => code,
                SpecialIndent::Outdent => code - unit,
                SpecialIndent::DoNotChange => {
                    let width = self.options.tab_width.max(1);
                    let columns = token.gap.tabs as usize * width + token.gap.spaces as usize;
                    i32::try_from(columns).unwrap_or(i32::MAX)
                }
            };
        }
        // `stick_comment` (on by default) leaves a comment written at column zero there.
        if self.options.stick_comment
            && token.kind.is_comment()
            && newlines > 0
            && token.gap.newlines > 0
            && token.gap.tabs == 0
            && token.gap.spaces == 0
        {
            return 0;
        }
        if newlines > 0
            && token.kind.is_comment()
            && let Some(next) = self.next_code(i)
            && self.tokens[next].text(self.src) == ":"
            && matches!(
                self.layout.expressions.conditional[next],
                Some((_, _, true))
            )
            && let Some(frame) = self.open_frame(FrameKind::Conditional)
            && !frame.broken
        {
            // A comment in front of the `:` of a ladder belongs to the rung above it.
            return self.conditional_indent(frame) + self.wrap_columns();
        }
        if newlines > 0 {
            // A closing delimiter on its own line aligns with the line that opened it.
            if let Some(column) = closing_paren_indent {
                return column;
            }
        }
        if let Some(frame) = popped {
            return frame.open_indent;
        }
        let base = self
            .stack
            .last()
            .map(|frame| frame.case_indent.unwrap_or(frame.content_indent))
            .unwrap_or(0);

        if self.is_case_label(i) {
            return self
                .stack
                .last()
                .map(|frame| {
                    frame.open_indent + self.extra_columns(self.options.indent_switch_labels)
                })
                .unwrap_or(base);
        }
        // A comment that introduces a `case` label sits at the label's indent.
        if token.kind.is_comment()
            && self
                .next_code(i)
                .is_some_and(|next| self.is_case_label(next))
        {
            if let Some(frame) = self.stack.last() {
                if frame.kind == BraceKind::SwitchStatement {
                    return frame.open_indent
                        + self.extra_columns(self.options.indent_switch_labels);
                }
            }
        }

        if newlines > 0 {
            if token.ast.in_query
                && let Some(&indent) = self.let_breaks.get(&i)
            {
                return indent;
            }
            match token.ast.query_token {
                QueryToken::Clause(start) | QueryToken::Into(start) => {
                    if let Some(query) = self.queries.get(&start) {
                        return query.clause_indent;
                    }
                }
                QueryToken::Operand(start) | QueryToken::LetValue { owner: start, .. } => {
                    if let Some(query) = self.queries.get(&start) {
                        return query.operand_indent;
                    }
                }
                QueryToken::Direction(_) => return self.cur_line_column + self.wrap_columns(),
                _ => {}
            }
        }
        let mut indent = base;
        // Continuation lines of a binary chain, a call chain or a broken list may align
        // under the expression start (`align_multiline_*`, `outdent_*`).
        if newlines > 0
            && let Some(column) = self.aligned_continuation(i, base, unit)
        {
            return column;
        }
        let paren_inner = match (self.paren_stack.last(), self.stack.last()) {
            (Some(paren), Some(frame)) => paren.seq > frame.seq,
            (Some(_), None) => true,
            _ => false,
        };
        if newlines > 0
            && token.kind.is_comment()
            && let Some(next) = self.next_code(i)
            && (self.is_continuation(next) || self.tokens[next].ast.stmt_parent != StmtKind::None)
        {
            // A comment inside an expression or above an unbraced body sits where the code
            // it precedes goes.
            return self.line_indent(next, newlines, None, false, None);
        }
        if newlines > 0
            && let Some(column) = self.expression_continuation(i, unit)
        {
            return column;
        }
        if paren_inner
            && newlines > 0
            && !self.is_statement_label(i)
            && !matches!(token.text(self.src), "{" | "}")
        {
            let frame = self.paren_stack.last();
            // The attributes of one section line up behind its bracket.
            let open = self.layout.enclosing_open[i];
            if open != usize::MAX && self.tokens[open].ast.bracket == BracketKind::Attribute {
                return frame.map_or(base, |frame| frame.content_column);
            }
            // ReSharper aligns a broken `for` header and a chopped compound condition with
            // the first token after the `(`.
            if frame.is_some_and(|frame| frame.kind == ParenKind::For) || self.force_chop_operand(i)
            {
                return frame.map_or(base, |frame| frame.content_column);
            }
            // Lines inside a broken argument/parameter list indent one level past the line
            // that opened the delimiter, not past the enclosing block.
            let open = frame.map_or(base, |frame| frame.indent);
            let step = unit
                * i32::try_from(self.options.indent.continuous_indent_multiplier)
                    .unwrap_or(1)
                    .max(1);
            return open + step;
        }
        if newlines > 0 && token.text(self.src) == "{" {
            // A block written directly under a `case` label aligns with the label, not with
            // the case contents (ReSharper's switch formatting).
            if let Some(frame) = self.stack.last() {
                if frame.kind == BraceKind::SwitchStatement
                    && i > 0
                    && self.tokens[i - 1].text(self.src) == ":"
                    && self.tokens[i - 1].ast.colon == ColonKind::SwitchLabel
                {
                    return frame.open_indent
                        + self.extra_columns(self.options.indent_switch_labels);
                }
            }
            // Object/collection/`with` initializers and switch-expression bodies align with
            // the expression's line, which may itself be a continuation.
            if token.ast.brace == BraceKind::Initializer
                && self.layout.brace_inline[i]
                && !self.prev_code(i).is_some_and(|prev| {
                    matches!(self.tokens[prev].text(self.src), "{" | "," | "(" | "[")
                })
            {
                return match self.open_frame(FrameKind::Chain) {
                    Some(frame) if self.layout.match_close[i] + 1 == frame.end => frame.operands,
                    _ => self.cur_line_column + self.wrap_columns(),
                };
            }
            if matches!(
                token.ast.brace,
                BraceKind::Initializer | BraceKind::SwitchExpression
            ) {
                let prev = self.prev_code(i);
                if prev.is_some_and(|prev| {
                    matches!(self.tokens[prev].text(self.src), "{" | "," | "(" | "[")
                }) && !paren_inner
                {
                    // The braces are an element of their own.
                    return base;
                }
                return self.block_indent(i);
            }
            // Declaration bodies align with the declaration, even when it ends with a
            // wrapped constraint clause.
            if matches!(
                token.ast.brace,
                BraceKind::TypeBody
                    | BraceKind::NamespaceBody
                    | BraceKind::EnumBody
                    | BraceKind::AccessorList
            ) {
                return base;
            }
            // Control-flow and lambda bodies align with the line that introduced them. A
            // header ending in `)`/`]` may itself be a brace-less nested body, so use the
            // line that opened the delimiter.
            if token.ast.brace_owner == BraceOwner::Control
                || matches!(
                    token.ast.brace_owner,
                    BraceOwner::Lambda | BraceOwner::AnonymousMethod
                )
            {
                if matches!(
                    token.ast.brace_owner,
                    BraceOwner::Lambda | BraceOwner::AnonymousMethod
                ) {
                    // A lambda body inside a broken call argument list indents one level
                    // past the line that opened the call.
                    let open = self.layout.enclosing_open[i];
                    if open != usize::MAX
                        && self.tokens[open].text(self.src) == "("
                        && let Some(paren) = self.paren_stack.last()
                    {
                        if matches!(
                            paren.kind,
                            ParenKind::ArgumentList
                                | ParenKind::ParameterList
                                | ParenKind::PrimaryConstructorParameterList
                                | ParenKind::AttributeArguments
                        ) {
                            return self.argument_block_indent(i, open, paren);
                        }
                    }
                    // A head that spans several lines still aligns its body with the line
                    // that introduced it, not with the last line of the head.
                    if let Some(prev) = self.prev_code(i) {
                        match self.tokens[prev].text(self.src) {
                            "=>" if self.prev_code(prev).is_some_and(|close| {
                                let open = self.layout.match_close[close];
                                open != usize::MAX && self.tokens[open].ast.lambda_parameter_list
                            }) =>
                            {
                                if let Some(column) = self.last_closed_paren_indent {
                                    return column;
                                }
                            }
                            ")" => {
                                if let Some(column) = self.last_closed_paren_indent {
                                    return column;
                                }
                            }
                            "delegate" => return base,
                            _ => {}
                        }
                    }
                    return self.cur_line_column;
                }
                let after_header = self
                    .prev_code(i)
                    .is_some_and(|p| matches!(self.tokens[p].text(self.src), ")" | "]"));
                if after_header {
                    if let Some(column) = self.last_closed_paren_indent {
                        return column;
                    }
                }
                return self.cur_line_column;
            }
            // Declaration bodies and bare blocks align with their enclosing scope.
            return base;
        }
        if newlines > 0
            && matches!(token.text(self.src), "else" | "catch" | "finally")
            && self
                .prev_code(i)
                .is_some_and(|p| self.tokens[p].text(self.src) == "}")
        {
            // These keywords align with the closing brace of the construct above them, which
            // may itself sit in a brace-less nested body.
            return self.cur_line_column;
        }
        // A statement that is the direct body of another statement indents one level past
        // that statement, except for the `indent_nested_*_stmt` kinds.
        if newlines > 0
            && token.ast.stmt_start != StmtKind::None
            && token.ast.stmt_parent != StmtKind::None
        {
            if let Some(&parent_indent) = self.stmt_indent.get(&token.ast.stmt_parent_start) {
                // The statement after a `label:` keeps the label's indent.
                let step = if token.ast.stmt_parent == StmtKind::Labeled
                    || self.flat_nested_statement(i)
                {
                    0
                } else {
                    unit
                };
                return parent_indent + step;
            }
        }
        if newlines > 0 && token.text(self.src) == "where" && !self.options.indent.type_constraints
        {
            // `indent_type_constraints = false` keeps the constraint clause at the
            // declaration's own indent.
            return base;
        }
        if self.is_statement_label(i) {
            indent = if self.options.indent.outdent_statement_labels {
                base - unit
            } else {
                match self.options.indent_labels {
                    crate::config::LabelIndent::OneLessThanCurrent => base - unit,
                    crate::config::LabelIndent::FlushLeft => 0,
                    crate::config::LabelIndent::NoChange => base,
                }
            };
        } else if newlines > 0 && (wrapped || self.is_continuation(i)) {
            indent += self.wrap_columns();
        }
        if newlines > 0 {
            // Entries of a base list whose colon starts a continuation line sit one level
            // deeper than the colon.
            let owner = self.layout.base_owner[i];
            if owner != usize::MAX && owner != i && self.base_colon_break[owner] {
                match self.base_align.get(&owner) {
                    Some(&column) if self.options.align.multiline_extends_list => indent = column,
                    _ => indent += self.wrap_columns(),
                }
            }
        }
        if newlines > 0
            && self.layout.base_owner[i] != usize::MAX
            && self.is_continuation(i)
            && self.directive_between_previous_code(i)
        {
            // Preprocessor directives do not interrupt a declaration: `#else` between two
            // items of a base list must not reset the continuation indent to the body level.
            indent = self.last_code_indent;
        }
        indent
    }

    /// Column of a line that continues an expression somewhere other than at a list element,
    /// an operator or a dot.
    fn expression_continuation(&self, i: usize, unit: i32) -> Option<i32> {
        let token = &self.tokens[i];
        let text = token.text(self.src);
        if self.layout.generic_close[i] {
            return self.angle_indents.last().copied();
        }
        if token.ast.brace == BraceKind::Pattern && text == "{" {
            return match self
                .prev_code(i)
                .map_or("", |prev| self.tokens[prev].text(self.src))
            {
                "{" | "," | "(" | "[" | "?[" => None,
                // An expanded pattern is a block below its test.
                "is" if !self.layout.brace_inline[i] => Some(self.effective_indent(i)),
                "is" | "not" | "and" | "or" => self.pattern_indent(),
                _ => Some(self.effective_indent(i)),
            };
        }
        if text == "," {
            // A comma alone on its line stays in the list it separates.
            return self
                .paren_stack
                .last()
                .filter(|_| self.inside_element_list(i))
                .map(|paren| paren.indent + self.wrap_columns());
        }
        if matches!(text, "{" | "}" | ")" | "]") || !self.is_continuation(i) {
            return None;
        }
        if self.layout.inside_generics[i] {
            return self
                .angle_indents
                .last()
                .map(|indent| indent + self.wrap_columns());
        }
        let prev = self.prev_code(i)?;
        let prev_text = self.tokens[prev].text(self.src);
        if matches!(prev_text, "(" | "[" | "?[" | "," | ";" | "{" | "}") {
            return None;
        }
        // Declaration clauses and query clauses are indented from their declaration or
        // statement instead.
        if token.ast.in_query
            || self.layout.base_owner[i] != usize::MAX
            || token_kind_is_where_clause(self.tokens, self.src, i)
            || token.ast.has(flags::CONSTRAINT)
            || token.ast.colon == ColonKind::ConstructorInitializer
            || self.tokens[prev].ast.bracket == BracketKind::Attribute
            || token.ast.stmt_start != StmtKind::None
        {
            return None;
        }
        if text == ";" {
            return None;
        }
        if matches!(text, "or" | "and" | "is" | "as") || matches!(prev_text, "or" | "and") {
            return self.pattern_indent();
        }
        if self.layout.expressions.binary_operator[prev]
            && let Some(frame) = self.open_frame(FrameKind::Binary)
        {
            return Some(frame.column);
        }
        // What follows a comment line, or the other branch of a directive, lines up with it.
        if self.line_start.is_some_and(|start| {
            self.tokens[start].kind.is_comment()
                || (start > 0
                    && self.tokens[start - 1].kind == TokenKind::Directive
                    && self.directive_between_previous_code(i))
        }) {
            return Some(self.last_code_column);
        }
        if (prev_text == ":" && self.tokens[prev].ast.colon == ColonKind::Ternary
            || prev_text == "?" && self.tokens[prev].ast.operator == OperatorKind::Ternary)
            && let Some(frame) = self.open_frame(FrameKind::Conditional)
        {
            return Some(self.conditional_indent(frame));
        }
        if prev_text == "=>"
            && let Some(close) = self.line_start
            && self.tokens[close].text(self.src) == ")"
            && self.layout.match_close[close] != usize::MAX
            && self.heads_broken_lambda(self.layout.match_close[close])
        {
            // The body lines up with the end of the parameter list.
            return Some(self.cur_line_column);
        }
        let base = self.effective_indent(i);
        if text == "(" && prev_text == "delegate" {
            return Some(base);
        }
        if text == "["
            && token.ast.bracket == BracketKind::CollectionExpression
            && self.collection_multiline(i)
        {
            // A collection on its own line is a block, not a continuation.
            return Some(self.block_indent(i));
        }
        if prev_text == ":" && self.tokens[prev].ast.colon == ColonKind::NamedArgument {
            return Some(base);
        }
        let open = self.layout.enclosing_open[i];
        if prev_text == "="
            && open != usize::MAX
            && self.tokens[open].ast.brace == BraceKind::Initializer
            && self.starts_frame(i, FrameKind::Binary)
        {
            return Some(base);
        }
        if prev_text == "=" && self.directive_between_previous_code(i) {
            return Some(base + self.wrap_columns() + unit);
        }
        Some(base + self.wrap_columns())
    }

    /// Whether the line being continued is an operand of `frame` that starts with a `(`.
    fn pattern_flush(&self, frame: &OpenFrame) -> bool {
        self.line_start.is_some_and(|start| {
            start > frame.start
                && self.layout.expressions.binary_operator[start]
                && self
                    .tokens
                    .get(start + 1)
                    .is_some_and(|operand| operand.text(self.src) == "(")
        })
    }

    /// Column of an `is`, `and` or `or` that starts a line.
    fn pattern_indent(&self) -> Option<i32> {
        let mut frames = self.open_frames.iter().rev().peekable();
        while let Some(frame) = frames.next() {
            match frame.kind {
                FrameKind::Binary if !frame.broken => {
                    return Some(frame.base + self.wrap_columns());
                }
                // An operand that starts with a parenthesis keeps its pattern flush.
                FrameKind::Binary if self.pattern_flush(frame) => return Some(frame.column),
                FrameKind::Binary => return Some(frame.column + self.wrap_columns()),
                FrameKind::Pattern => {
                    let header = frames.peek().filter(|outer| {
                        outer.kind == FrameKind::Header && outer.start == frame.start
                    });
                    return Some(match header {
                        // ReSharper keeps the pattern of an `if` flush with its test, but
                        // indents the one of an exception filter.
                        Some(outer) if !self.is_filter(outer.start) => outer.column,
                        Some(outer) => outer.column + self.wrap_columns(),
                        None => frame.base + self.wrap_columns(),
                    });
                }
                _ => {}
            }
        }
        None
    }

    /// Whether the header content starting at token `start` belongs to a `when` filter.
    fn is_filter(&self, start: usize) -> bool {
        start >= 2 && self.tokens[start - 2].text(self.src) == "when"
    }

    /// Whether an expression of `kind` starts at token `i`, which is not written yet.
    fn starts_frame(&self, i: usize, kind: FrameKind) -> bool {
        self.layout
            .expressions
            .frames
            .iter()
            .skip(self.next_frame)
            .take_while(|frame| frame.start <= i)
            .any(|frame| frame.start == i && frame.kind == kind)
    }

    /// Column of a brace or bracket block that belongs to the expression before it.
    fn block_indent(&self, i: usize) -> i32 {
        // Behind the parenthesis of a call the block is part of its content.
        let open = self.layout.enclosing_open[i];
        if open != usize::MAX
            && self.tokens[open].text(self.src) == "("
            && self.tokens[open].ast.paren == ParenKind::ArgumentList
            && let Some(paren) = self.paren_stack.last()
            && paren.line == self.line
        {
            return self.argument_block_indent(i, open, paren);
        }
        self.effective_indent(i)
    }

    /// Key under which the alignment of token `i`'s expression is recorded. Statements use
    /// their start byte; tokens outside a statement (an expression body, an initializer)
    /// use the start byte of the innermost expression that introduces them.
    fn expression_owner(&self, i: usize) -> Option<usize> {
        let expression = self.layout.expr_owner[i];
        if expression != usize::MAX {
            return Some(usize::MAX - expression);
        }
        let statement = self.tokens[i].ast.stmt_owner_start;
        (statement != usize::MAX).then_some(statement)
    }

    /// Column of a continuation line that starts with a binary operator, a member-access
    /// dot or a list comma, when ReSharper aligns or outdents it instead of indenting it.
    fn aligned_continuation(&self, i: usize, base: i32, unit: i32) -> Option<i32> {
        let token = &self.tokens[i];
        if self.layout.inside_inline[i] {
            return None;
        }
        let text = token.text(self.src);
        let options = &self.options.align;
        if self.layout.expressions.binary_operator[i]
            && let Some(frame) = self.open_frame(FrameKind::Binary)
        {
            let column = if options.multiline_binary_expressions_chain {
                frame.column
            } else {
                frame.base + self.wrap_columns()
            };
            return Some(if self.options.indent.outdent_binary_ops {
                column - i32::try_from(text.chars().count() + 1).unwrap_or(1)
            } else {
                column
            });
        }
        if matches!(text, "." | "?." | "with")
            && let Some(frame) = self.open_frame(FrameKind::Chain)
        {
            let column = if options.multiline_calls_chain {
                frame.column
            } else {
                self.chain_indent(frame)
            };
            return Some(if self.options.indent.outdent_dots {
                column - 1
            } else {
                column
            });
        }
        if (token.ast.operator == OperatorKind::Ternary || token.ast.colon == ColonKind::Ternary)
            && let Some(frame) = self.open_frame(FrameKind::Conditional)
        {
            return Some(self.conditional_indent(frame));
        }
        let owner = self.expression_owner(i);
        let expr = owner.and_then(|owner| self.expr_align.get(&owner).copied());
        let stmt = owner
            .and_then(|owner| {
                self.stmt_indent
                    .get(&owner)
                    .or_else(|| self.expr_indent.get(&owner))
                    .copied()
            })
            .unwrap_or(base);
        if token.ast.operator == OperatorKind::Binary && !self.layout.generic_close[i] {
            let column = if options.multiline_binary_expressions_chain {
                expr?
            } else {
                stmt + self.wrap_columns()
            };
            return Some(if self.options.indent.outdent_binary_ops {
                column - i32::try_from(text.chars().count() + 1).unwrap_or(1)
            } else {
                column
            });
        }
        if matches!(text, "." | "?.") {
            let column = if options.multiline_calls_chain {
                expr?
            } else {
                stmt + self.wrap_columns()
            };
            return Some(if self.options.indent.outdent_dots {
                column - 1
            } else {
                column
            });
        }
        if text == "," && self.options.indent.outdent_commas {
            // A comma that starts a line moves left so the following element lines up with
            // the list content.
            let column = match self.paren_stack.last() {
                Some(paren) => paren.indent + unit,
                None => stmt + self.wrap_columns(),
            };
            return Some(column - 2);
        }
        None
    }

    /// Whether token `i` starts a statement of the same kind as its enclosing statement,
    /// for the kinds ReSharper controls with `indent_nested_*_stmt` (default: not indented).
    fn flat_nested_statement(&self, i: usize) -> bool {
        let kind = self.tokens[i].ast.stmt_start;
        if kind == StmtKind::None || kind != self.tokens[i].ast.stmt_parent {
            return false;
        }
        let indent = &self.options.indent;
        let indented = match kind {
            StmtKind::For => indent.nested_for,
            StmtKind::Foreach => indent.nested_foreach,
            StmtKind::While => indent.nested_while,
            StmtKind::Lock => indent.nested_lock,
            StmtKind::Using => indent.nested_usings,
            StmtKind::UnsafeFixed => indent.nested_fixed,
            // Other nested statements are always indented one level.
            _ => return false,
        };
        !indented
    }

    /// Whether a directive sits between token `i` and the previous non-trivia token.
    fn directive_between_previous_code(&self, i: usize) -> bool {
        let mut p = i;
        while p > 0 {
            p -= 1;
            let kind = self.tokens[p].kind;
            if kind == TokenKind::Directive {
                return true;
            }
            if !self.tokens[p].is_trivia() {
                return false;
            }
        }
        false
    }

    /// Effective line-length limit for wrapping, when enabled.
    fn wrap_limit(&self) -> Option<usize> {
        if !self.options.wrap.enabled {
            return None;
        }
        self.options
            .wrap
            .max_length
            .or(self.options.max_line_length)
    }

    /// Extra indentation (in levels) applied to continuation lines.
    fn wrap_columns(&self) -> i32 {
        let unit = self.indent_unit_columns();
        let columns = i32::try_from(self.options.continuation_indent_size).unwrap_or(i32::MAX);
        let total = columns.max(unit)
            * i32::try_from(self.options.wrap.continuation_indent)
                .unwrap_or(1)
                .max(1)
            * i32::try_from(self.options.indent.continuous_indent_multiplier)
                .unwrap_or(1)
                .max(1);
        total
    }

    /// Decide once, at the first `from`, whether this query needs clause breaks
    /// or fits intact on a continuation line.
    fn query_placement(&self, i: usize, end_byte: usize, multiline: bool) -> (bool, bool) {
        let style = self.options.query_wrap_style();
        let end = self.tokens.partition_point(|token| token.start < end_byte);
        let keep_break = multiline
            && (self.options.keep.user_linebreaks
                || self.tokens[i..end]
                    .iter()
                    .any(|t| matches!(t.kind, TokenKind::LineComment | TokenKind::Directive)));
        let mut chop =
            style == WrapStyle::ChopAlways || (keep_break && style == WrapStyle::ChopIfLong);
        let mut move_whole = false;
        if !chop && let Some(limit) = self.wrap_limit() {
            let width = self.span_width(i, end)
                + usize::from(
                    self.tokens
                        .get(end)
                        .is_some_and(|t| t.text(self.src) == ";"),
                );
            if self.line_len + usize::from(i > 0 && self.layout.space_before[i]) + width > limit {
                let indent = self.line_indent(i, 1, None, true, None).max(0) as usize;
                // An invocation keeps its first argument after the opening parenthesis
                // and breaks the query at its clauses.
                let in_argument = i > 0 && self.tokens[i - 1].text(self.src) == "(";
                move_whole = !keep_break
                    && (!in_argument || self.tokens[i].gap.newlines > 0)
                    && indent + width <= limit;
                chop = !move_whole && style == WrapStyle::ChopIfLong;
            }
        }
        (
            chop,
            move_whole || ((chop || keep_break) && self.options.wrap.before_linq_expression),
        )
    }

    /// Keep a fluent call and its arguments together when splitting a query binding.
    /// Calls inside an argument list belong to that argument, not to the outer chain.
    fn wrap_let_value(&mut self, i: usize, owner: usize, end_byte: usize) {
        if !self.options.wrap.chained_method_calls || self.options.wrap.after_dot_in_method_calls {
            return;
        }
        let Some(limit) = self.wrap_limit() else {
            return;
        };
        let Some(query) = self.queries.get(&owner) else {
            return;
        };
        let end = self.tokens.partition_point(|t| t.start < end_byte);
        let width = self.span_width(i, end);
        let column = self.line_len + usize::from(self.should_space(i));
        if column + width <= limit
            || self.tokens[i..end].iter().any(Token::is_trivia)
            || self.tokens[i + 1..end].iter().any(|t| t.gap.newlines > 0)
        {
            return;
        }
        let mut calls = Vec::new();
        let mut j = i;
        while j < end {
            let text = self.tokens[j].text(self.src);
            if matches!(text, "(" | "[" | "{") {
                let close = self.layout.match_close[j];
                if close <= j || close >= end {
                    return;
                }
                j = close + 1;
            } else {
                if text == "."
                    && self
                        .tokens
                        .get(j + 2)
                        .is_some_and(|t| t.text(self.src) == "(")
                {
                    calls.push(j);
                }
                j += 1;
            }
        }
        if calls.is_empty() {
            return;
        }
        let next_clause_on_line = self.tokens.get(end).is_some_and(|t| t.gap.newlines == 0);
        let step = self.wrap_columns();
        let value_indent = if !query.chop && !next_clause_on_line {
            query.clause_indent + step
        } else {
            query.operand_indent
        };
        let first_call_end = calls.get(1).copied().unwrap_or(end);
        let first_width = self.span_width(i, first_call_end);
        let value_moves = column + first_width > limit
            && (value_indent.max(0) as usize + width <= limit
                || (next_clause_on_line && value_indent.max(0) as usize + first_width <= limit));
        let (line_column, chain_indent) = if value_moves {
            self.let_breaks.insert(i, value_indent);
            (value_indent.max(0) as usize, value_indent + step)
        } else {
            (column, query.operand_indent)
        };
        let mut line_width = line_column + self.span_width(i, calls[0]);
        for (n, &dot) in calls.iter().enumerate() {
            let next = calls.get(n + 1).copied().unwrap_or(end);
            let call_width = self.span_width(dot, next);
            if line_width + call_width > limit {
                self.let_breaks.insert(dot, chain_indent);
                line_width = chain_indent.max(0) as usize;
            }
            line_width += call_width;
        }
    }

    /// Where the attribute run ending at `close` (a `]`) belongs relative to its member.
    ///
    /// The `place_*_attribute_on_same_line` options override the per-declaration default;
    /// a long list, an XML doc comment above the member, or a multi-line declaration move
    /// the run onto its own line.
    fn attribute_placement(&self, close: usize) -> AttributePlacement {
        let start = self.attribute_run_start(close);
        let too_long = self.attribute_list_long(start);
        // `decl_start` sits on the attribute section, not on the member token.
        let declared = self.tokens[start].ast.decl_start;
        let configured = match declared {
            DeclKind::Field => Some(self.options.place.field_attribute_on_same_line),
            DeclKind::Type => Some(self.options.place.type_attribute_on_same_line),
            DeclKind::Invocable | DeclKind::LocalMethod => {
                Some(self.options.place.method_attribute_on_same_line)
            }
            DeclKind::Property | DeclKind::AutoProperty => {
                Some(self.options.place.accessorholder_attribute_on_same_line)
            }
            DeclKind::Accessor => Some(self.options.place.accessor_attribute_on_same_line),
            _ => None,
        };
        let kind_default = match configured {
            Some(SameLinePlacement::Always) => AttributePlacement::SameLine,
            Some(SameLinePlacement::Never) => AttributePlacement::OwnLine,
            Some(SameLinePlacement::IfOwnerIsSingleLine) => {
                AttributePlacement::SameLineIfSingleLine
            }
            None => self.tokens[close].ast.attribute,
        };
        match kind_default {
            // Fields and event fields stay on the declaration line unless the attribute
            // list itself is too long to fit.
            AttributePlacement::SameLine => {
                // An event moves below its attributes when it is documented; a field does not.
                let documented_event = self
                    .next_code(close)
                    .is_some_and(|member| self.tokens[member].ast.event_field)
                    && self.member_has_doc_comment(start);
                if too_long || documented_event || self.attribute_run_multiline(start, close) {
                    AttributePlacement::OwnLine
                } else {
                    AttributePlacement::SameLine
                }
            }
            AttributePlacement::SameLineIfSingleLine => {
                if too_long
                    || self.member_has_doc_comment(close + 1)
                    || self.attribute_section_multiline(close)
                    || self.declaration_multiline(close + 1)
                {
                    AttributePlacement::OwnLine
                } else {
                    AttributePlacement::SameLine
                }
            }
            other => other,
        }
    }

    /// Whether one of the attribute sections in `start..=close` spans lines.
    fn attribute_run_multiline(&self, start: usize, close: usize) -> bool {
        (start..=close).any(|j| {
            self.tokens[j].text(self.src) == "]"
                && self.tokens[j].ast.member_attribute
                && self.attribute_section_multiline(j)
        })
    }

    /// Last `]` of the contiguous run of attribute sections that starts at `close`.
    fn attribute_run_end(&self, close: usize) -> usize {
        let mut end = close;
        while let Some(next) = self.next_code(end) {
            if self.tokens[next].text(self.src) != "[" || !self.tokens[next].ast.member_attribute {
                break;
            }
            let match_close = self.layout.match_close[next];
            if match_close == usize::MAX {
                break;
            }
            end = match_close;
        }
        end
    }

    /// First token of the contiguous run of attribute sections that ends at `close`.
    fn attribute_run_start(&self, close: usize) -> usize {
        let mut close = close;
        loop {
            let open = self.matching_open_bracket(close);
            if open > 0 && self.tokens[open - 1].text(self.src) == "]" {
                close = open - 1;
            } else {
                return open;
            }
        }
    }

    fn matching_open_bracket(&self, close: usize) -> usize {
        let mut depth = 0i32;
        let mut j = close;
        loop {
            match self.tokens[j].text(self.src) {
                "]" => depth += 1,
                "[" => {
                    depth -= 1;
                    if depth == 0 {
                        return j;
                    }
                }
                _ => {}
            }
            if j == 0 {
                return 0;
            }
            j -= 1;
        }
    }

    /// Whether the attribute section list starting at `start` is long enough that ReSharper
    /// moves the decorated declaration onto its own line.
    fn attribute_list_long(&self, start: usize) -> bool {
        let mut len = 0usize;
        let mut depth = 0i32;
        let mut j = start;
        while j < self.tokens.len() {
            let text = self.tokens[j].text(self.src);
            let is_open = text == "[";
            let is_close = text == "]";
            if is_open {
                depth += 1;
            }
            if j > start && self.tokens[j].gap.newlines == 0 && self.should_space(j) {
                len += 1;
            }
            len += text.chars().count();
            if is_close {
                depth -= 1;
                if depth == 0 {
                    match self.next_code(j) {
                        Some(next)
                            if self.tokens[next].text(self.src) == "["
                                && self.tokens[next].gap.newlines == 0 =>
                        {
                            j = next;
                            continue;
                        }
                        _ => break,
                    }
                }
            }
            j += 1;
        }
        // The space between the attribute list and the declaration counts too.
        len + 1 >= self.options.space.max_attribute_length_for_same_line
    }

    /// Whether the attribute section ending at `close` (a `]`) spans several lines.
    fn attribute_section_multiline(&self, close: usize) -> bool {
        let open = self.layout.match_close[close];
        open != usize::MAX
            && (open + 1..=close).any(|j| {
                (self.tokens[j].gap.newlines > 0 && !self.joins_operand(j))
                    || self.tokens[j].text(self.src).contains('\n')
            })
    }

    /// Whether the declaration starting at `i` occupies more than one source line. Used to
    /// decide whether property/indexer attributes move to their own line.
    fn declaration_multiline(&self, i: usize) -> bool {
        let start_line = self.tokens[i].line;
        let mut depth = 0i32;
        let mut j = i;
        while j < self.tokens.len() {
            match self.tokens[j].text(self.src) {
                "{" | "(" | "[" => depth += 1,
                "}" | ")" | "]" => {
                    depth = (depth - 1).max(0);
                    if depth == 0
                        && self.tokens[j].text(self.src) == "}"
                        && self.tokens[j].ast.brace == BraceKind::AccessorList
                    {
                        // A property body can be followed by `= initializer;`.
                        let next = self.next_code(j);
                        if next.is_some_and(|n| self.tokens[n].text(self.src) == "=") {
                            j = next.unwrap_or(j);
                        } else {
                            return self.tokens[j].line != start_line;
                        }
                    }
                }
                ";" if depth == 0 => return self.tokens[j].line != start_line,
                _ => {}
            }
            j += 1;
        }
        false
    }

    /// Whether the collection expression opened at `i` spans more than one line.
    fn collection_multiline(&self, i: usize) -> bool {
        let mut depth = 0i32;
        for j in i..self.tokens.len() {
            if j > i && self.tokens[j].gap.newlines > 0 {
                return true;
            }
            match self.tokens[j].text(self.src) {
                "[" => depth += 1,
                "]" => {
                    depth -= 1;
                    if depth == 0 {
                        return false;
                    }
                }
                _ => {}
            }
        }
        false
    }

    /// Whether token `i` should start a wrapped line because the *next* run of tokens
    /// would not fit on the current one.
    fn should_wrap(&self, i: usize) -> bool {
        // `force_chop_compound_*` puts every operand of a compound condition on its own line.
        if self.force_chop_operand(i) {
            return true;
        }
        // Chopped lists and per-line element limits force breaks regardless of the
        // current line length (a re-flowed initializer keeps its element limit).
        if self.group_break(i) {
            return true;
        }
        // A construct whose written breaks are being removed stays on one line; the
        // collapse pass already checked that it fits.
        if self.layout.collapsed[i] || self.layout.paren_tight[i] {
            return false;
        }
        // `place_type_constraints_on_same_line = false` and
        // `place_constructor_initializer_on_same_line = false` move those clauses down.
        if token_kind_is_where_clause(self.tokens, self.src, i)
            && !self.options.place.type_constraints_on_same_line
        {
            return true;
        }
        if self.tokens[i].text(self.src) == ":"
            && self.tokens[i].ast.colon == ColonKind::ConstructorInitializer
            && !self.options.place.constructor_initializer_on_same_line
        {
            return true;
        }
        // Base lists break on one side of their colon, not at their commas.
        if let Some(wrap) = self.extends_break(i) {
            return wrap;
        }
        // A type name moves down when it cannot stay on the declaration line.
        if let Some(wrap) = self.type_name_break(i) {
            return wrap;
        }
        // A constraint clause first moves as a whole.
        if let Some(wrap) = self.constraint_break(i) {
            return wrap;
        }
        // `wrap_after_…_lpar` / `wrap_before_…_rpar` placement preferences.
        if let Some(wrap) = self.lpar_break(i) {
            return wrap;
        }
        if let Some(wrap) = self.rpar_break(i) {
            return wrap;
        }
        if let Some(wrap) = self.pattern_break(i) {
            return wrap;
        }
        // Outer break points are preferred over the ones inside the value they introduce.
        if let Some(wrap) = self.value_break(i) {
            return wrap;
        }
        if let Some(wrap) = self.operator_break(i) {
            return wrap;
        }
        if self.lone_operand_break(i) || self.breaks_behind_block(i) || self.nested_operand_break(i)
        {
            return true;
        }
        // ReSharper does not break right after a lambda arrow, nor in front of one whose body
        // starts on the next line anyway.
        if i > 0 && self.tokens[i - 1].text(self.src) == "=>" {
            return false;
        }
        if self.tokens[i].text(self.src) == "=>"
            && self.tokens.get(i + 1).is_some_and(|body| {
                body.text(self.src) == "{"
                    && body.ast.brace_owner == BraceOwner::Lambda
                    && !self.layout.brace_inline[i + 1]
            })
        {
            return false;
        }
        let Some(limit) = self.wrap_limit() else {
            return false;
        };
        if !self.layout.wrap_candidate[i] || self.layout.inside_inline[i] {
            return false;
        }
        // Inside an initializer body ReSharper wraps between elements only: an element
        // (`A = 0`) is never split at its own `=` or operator.
        if self.inside_initializer_element(i) {
            return false;
        }
        // Switch-expression arms keep their source layout (the whole expression is usually
        // already formatted by ReSharper).
        if self
            .stack
            .last()
            .is_some_and(|frame| frame.kind == BraceKind::SwitchExpression)
            && !self.tokens[i].ast.pattern_operator
            && !self.list_element(i)
        {
            return false;
        }
        let token = &self.tokens[i];
        if token.is_trivia()
            || token.kind == TokenKind::Directive
            || token.ast.switch_section_inline
        {
            return false;
        }

        if matches!(token.text(self.src), "." | "?.")
            && let Some(end) = self.call_segment_end(i)
        {
            // A call moves down together with its arguments.
            let space = usize::from(self.should_space(i));
            let semicolon = self
                .tokens
                .get(end)
                .is_some_and(|token| token.text(self.src) == ";");
            let width = self.span_width_first_line(i, end) + usize::from(semicolon);
            return self.line_len + space + width > limit;
        }

        // A dotted name fills the line; everything else is measured with the names in it.
        let dotted_name = self.layout.expressions.plain_dot[i];
        let mut width = usize::from(self.should_space(i));
        let mut j = i;
        while j < self.tokens.len() {
            let current = &self.tokens[j];
            if j > i {
                if self.hangs(j) || self.pattern_end(j).is_some() {
                    break;
                }
                if (self.layout.wrap_candidate[j]
                    && (dotted_name || !self.layout.expressions.plain_dot[j])
                    && !self.inside_initializer_element(j))
                    || self.newlines_before(j) > 0
                {
                    break;
                }
                if self.should_space(j) {
                    width += 1;
                }
            }
            let text = current.text(self.src);
            // Tokens that already span several lines cannot be moved onto one line;
            // wrapping before such a run would not shorten it.
            if text.contains('\n') || text.contains('\r') {
                return false;
            }
            width += text.chars().count();
            if width > limit {
                break;
            }
            j += 1;
        }
        self.line_len + width > limit
    }

    /// Whether the first argument of a call, a single token too long for the line, moves
    /// below the `(`.
    fn lone_operand_break(&self, i: usize) -> bool {
        let Some(limit) = self.wrap_limit() else {
            return false;
        };
        let token = &self.tokens[i];
        if i == 0
            || i + 1 >= self.tokens.len()
            || self.tokens[i - 1].text(self.src) != "("
            || self.tokens[i - 1].ast.paren != ParenKind::ArgumentList
            || !matches!(token.kind, TokenKind::String | TokenKind::Ident)
            || token.text(self.src).contains('\n')
            || self.layout.inside_inline[i]
        {
            return false;
        }
        let next = self.tokens[i + 1].text(self.src);
        if !matches!(next, "," | ")") {
            return false;
        }
        let width = self.line_len + self.span_width(i, i + 2);
        // A `;` alone is no reason to move an argument that would not start further left.
        let below = usize::try_from(self.cur_line_column + self.wrap_columns()).unwrap_or(0);
        let semicolon = next == ")"
            && below < self.line_len
            && self
                .tokens
                .get(i + 2)
                .is_some_and(|token| token.text(self.src) == ";");
        width + usize::from(semicolon) > limit
    }

    /// End of the call `.Name(…)` that starts at the dot `i`, when its arguments fit on the
    /// line it would move to.
    fn call_segment_end(&self, i: usize) -> Option<usize> {
        let level = self.layout.enclosing_open[i];
        let mut j = i + 1;
        while j < self.tokens.len() && self.layout.enclosing_open[j] == level {
            match self.tokens[j].text(self.src) {
                "(" => break,
                "." | "?." | ";" | "," | ")" | "]" | "}" | "[" | "{" => return None,
                _ => j += 1,
            }
        }
        let close = *self.layout.match_close.get(j)?;
        if close == usize::MAX {
            return None;
        }
        let limit = self.wrap_limit()?;
        let column = self
            .open_frame(FrameKind::Chain)
            .map_or(0, |frame| frame.base + self.wrap_columns());
        let width = self.span_width_first_line(i, self.hanging_end(i, close + 1));
        (usize::try_from(column).unwrap_or(0) + width <= limit).then_some(close + 1)
    }

    /// End of the value that starts at `start`: the separator or closer after it.
    fn value_end(&self, start: usize) -> usize {
        let level = self.layout.enclosing_open[start];
        let mut j = start;
        while j < self.tokens.len() {
            let text = self.tokens[j].text(self.src);
            if self.layout.enclosing_open[j] == level
                && !self.layout.inside_generics[j]
                && matches!(text, ";" | ",")
            {
                return j;
            }
            if level != usize::MAX && j == self.layout.match_close[level] {
                return j;
            }
            j = match text {
                "(" | "[" | "?[" | "{" if self.layout.match_close[j] != usize::MAX => {
                    self.layout.match_close[j] + 1
                }
                _ => j + 1,
            };
        }
        self.tokens.len()
    }

    /// Whether `i` starts an element of a tuple or an argument behind the first one.
    fn list_element(&self, i: usize) -> bool {
        let open = self.layout.enclosing_open[i];
        i > 0
            && open != usize::MAX
            && matches!(
                self.tokens[open].ast.paren,
                ParenKind::Tuple | ParenKind::ArgumentList
            )
            && self.tokens[i - 1].text(self.src) == ","
            && self.layout.enclosing_open[i - 1] == open
    }

    /// Whether the `)` at `close` ends a call whose only argument is a lambda and may be left
    /// on a line of its own, so that what precedes it only has to fit without it.
    fn hangs(&self, close: usize) -> bool {
        let open = self.layout.match_close[close];
        self.tokens[close].text(self.src) == ")"
            && open != usize::MAX
            && self.group_spec(open).is_some_and(|spec| spec.before_rpar)
            && self.holds_single_lambda(open)
            && !self.tokens[open + 1..close].iter().any(|token| {
                token.text(self.src) == "{"
                    && matches!(
                        token.ast.brace_owner,
                        BraceOwner::Lambda | BraceOwner::AnonymousMethod
                    )
            })
    }

    /// End of `start..end` without a closing `)` that can hang below it.
    fn hanging_end(&self, start: usize, end: usize) -> usize {
        if end > start + 1 && self.hangs(end - 1) {
            end - 1
        } else {
            end
        }
    }

    /// Whether the tokens `from..to` are written on one line and stay there.
    fn stays_on_one_line(&self, from: usize, to: usize) -> bool {
        (from..to).all(|j| {
            let token = &self.tokens[j];
            let text = token.text(self.src);
            // The `)` behind a lone lambda may sit on a line of its own.
            let closes_lambda = text == ")"
                && self.layout.match_close[j] != usize::MAX
                && self.holds_single_lambda(self.layout.match_close[j]);
            // Its head joins the `(`.
            let opens_lambda = j > 0
                && self.tokens[j - 1].text(self.src) == "("
                && self.holds_single_lambda(j - 1);
            (j == from || token.gap.newlines == 0 || closes_lambda || opens_lambda)
                && !text.contains('\n')
                && !token.is_trivia()
                && (text != "{" || self.layout.brace_inline[j])
        })
    }

    /// Whether a value of `width` columns fits on the continuation line before token `i`.
    fn fits_below(&self, i: usize, width: usize, limit: usize) -> bool {
        let column = self.effective_indent(i) + self.wrap_columns();
        usize::try_from(column).unwrap_or(0) + width <= limit
    }

    /// The `{` of the expanded body when the value `from..to` is a lambda with a block body and
    /// a head on one line.
    fn lambda_head(&self, from: usize, to: usize) -> Option<usize> {
        let level = self.layout.enclosing_open[from];
        let arrow = (from..to).find(|&j| {
            self.layout.enclosing_open[j] == level && self.tokens[j].text(self.src) == "=>"
        })?;
        let brace = arrow + 1;
        (brace < to
            && self.tokens[brace].ast.brace_owner == BraceOwner::Lambda
            && self.tokens[brace].text(self.src) == "{"
            && !self.layout.brace_inline[brace]
            && self.stays_on_one_line(from, brace))
        .then_some(brace)
    }

    /// End of the expression that the one-line pattern `{ … }` at `open` finishes, with its
    /// designation and the closers and separators behind it.
    fn pattern_end(&self, open: usize) -> Option<usize> {
        let test = self.prev_code(open)?;
        if self.tokens[open].text(self.src) != "{"
            || self.tokens[open].ast.brace != BraceKind::Pattern
            || !self.layout.brace_inline[open]
            || self.layout.match_close[open] == usize::MAX
            || !matches!(self.tokens[test].text(self.src), "is" | "not")
        {
            return None;
        }
        let mut end = self.layout.match_close[open] + 1;
        if self
            .tokens
            .get(end)
            .is_some_and(|token| token.kind == TokenKind::Ident && token.gap.newlines == 0)
        {
            end += 1;
        }
        while self.tokens.get(end).is_some_and(|token| {
            token.gap.newlines == 0
                && matches!(token.text(self.src), ")" | "]" | ";" | ",")
                && !self.hangs(end)
        }) {
            end += 1;
        }
        Some(end)
    }

    /// The one-line property pattern that ends the value `start..end`.
    fn closing_pattern(&self, start: usize, end: usize) -> Option<usize> {
        let level = self.layout.enclosing_open[start];
        (start..end).rev().find(|&j| {
            self.layout.enclosing_open[j] == level
                && self.pattern_end(j).is_some_and(|last| last >= end)
        })
    }

    /// Break in front of a one-line property pattern that does not fit behind its `is`.
    fn pattern_break(&self, i: usize) -> Option<bool> {
        let limit = self.wrap_limit()?;
        if self.layout.inside_inline[i] {
            return None;
        }
        let end = self.pattern_end(i)?;
        Some(self.line_len + 1 + self.span_width_first_line(i, end) > limit)
    }

    /// Break decision in front of a value: after `=`, before an expression body or lambda
    /// `=>`, after the `=>` of a switch arm.
    ///
    /// ReSharper moves the value down as a whole when it fits there and only breaks inside
    /// it otherwise. A terminating `;` does not count.
    fn value_break(&self, i: usize) -> Option<bool> {
        let wrap = &self.options.wrap;
        let limit = self.wrap_limit()?;
        let token = &self.tokens[i];
        if token.is_trivia() || self.layout.inside_inline[i] || self.layout.inside_generics[i] {
            return None;
        }
        let text = token.text(self.src);
        let prev = self.prev_code(i)?;
        if prev + 1 != i {
            return None;
        }
        let prev_text = self.tokens[prev].text(self.src);
        let space = usize::from(self.layout.space_before[i]);
        let open = self.layout.enclosing_open[i];
        let brace = if open == usize::MAX {
            BraceKind::None
        } else {
            self.tokens[open].ast.brace
        };

        if text == "=>" && brace != BraceKind::SwitchExpression {
            let body = self.next_code(i)?;
            if !wrap.before_arrow_with_expressions
                || matches!(self.tokens[body].text(self.src), "{" | "[")
            {
                return None;
            }
            let end = self.value_end(i);
            // An object initializer that moves below its expression does not count.
            let brace = self.layout.match_close[end - 1];
            let head_end = if brace != usize::MAX && self.layout.moved_brace[brace] {
                brace
            } else {
                end
            };
            if self.line_len + space + self.span_width_first_line(i, head_end) <= limit {
                return Some(false);
            }
            // A pattern at the end of the body moves below its `is` instead.
            if let Some(brace) = self.closing_pattern(body, end)
                && self.line_len + space + self.span_width(i, brace) <= limit
            {
                return Some(false);
            }
            if !self.stays_on_one_line(i, end) {
                return Some(true);
            }
            if !self.fits_below(i, self.span_width(i, self.hanging_end(i, end)), limit) {
                // Breaking inside the body is left to its own operators or arguments.
                return Some(match self.trailing_call(body, end) {
                    Some(call) => {
                        (self.holds_single_lambda(call) && !self.hangs(end - 1))
                            || self.line_len + space + self.span_width(i, call + 1) > limit
                    }
                    None => !(body + 1..end).any(|j| {
                        self.layout.wrap_candidate[j]
                            && self.layout.enclosing_open[j] == self.layout.enclosing_open[body]
                    }),
                });
            }
            if self.tokens[prev].ast.has(flags::LAMBDA) || token.ast.has(flags::LAMBDA) {
                // Breaking the arguments wins while the call starts well before the margin.
                // An assigned value is measured from where it would start below its `=`.
                let shift = match self.value_start {
                    Some((line, column)) if line == self.line => {
                        column - self.cur_line_column - self.wrap_columns()
                    }
                    _ => 0,
                };
                let shift = usize::try_from(shift).unwrap_or(0);
                return Some(self.trailing_call(body, end).is_none_or(|call| {
                    self.holds_single_lambda(call)
                        || self.line_len + space + self.span_width(i, call + 1) - shift
                            > limit * 3 / 4
                }));
            }
            return Some(true);
        }

        if prev_text == "=>"
            && !wrap.before_arrow_with_expressions
            && self.tokens[prev].ast.has(flags::LAMBDA)
            && brace != BraceKind::SwitchExpression
            && !matches!(text, "{" | "[" | "new")
        {
            // The body of a lambda moves below the arrow when it does not fit behind it.
            let end = self.value_end(i);
            if !self.stays_on_one_line(i, end) || self.closing_pattern(i, end).is_some() {
                return None;
            }
            let mut tail = end;
            while self.tokens.get(tail).is_some_and(|token| {
                token.gap.newlines == 0 && matches!(token.text(self.src), ")" | "]" | "," | ";")
            }) {
                tail += 1;
            }
            let width = self.span_width(i, tail);
            return (self.line_len + space + width > limit && self.fits_below(i, width, limit))
                .then_some(true);
        }

        if prev_text == "return" {
            // A value that cannot be broken leaves the keyword behind when it is too long.
            let end = self.value_end(i);
            let atomic = end == i + 1;
            return (atomic
                && matches!(token.kind, TokenKind::String | TokenKind::Ident)
                && !text.contains('\n')
                && self.line_len + space + self.span_width(i, end) + 1 > limit)
                .then_some(true);
        }
        let arm = prev_text == "=>" && brace == BraceKind::SwitchExpression;
        let assigned = !wrap.before_eq
            && prev_text != "=>"
            && is_assignment_operator(prev_text)
            && !(brace == BraceKind::Initializer && self.starts_frame(i, FrameKind::Conditional));
        let body = prev_text == "=>"
            && !wrap.before_arrow_with_expressions
            && self.tokens[prev].ast.has(flags::EXPRESSION_BODIED)
            && !self.tokens[prev].ast.has(flags::LAMBDA);
        if arm || assigned || body {
            if matches!(text, "{") {
                return None;
            }
            let end = self.value_end(i);
            if let Some(head) = self.lambda_head(i, end) {
                // The head of a lambda moves in one piece; its body follows on the next line.
                let width = self.span_width(i, head);
                let moves =
                    self.line_len + space + width > limit && self.fits_below(i, width, limit);
                return (arm || moves).then_some(moves);
            }
            if !self.stays_on_one_line(i, end) {
                return arm.then_some(false);
            }
            // The separator stays on the line of the value.
            let separator = self
                .tokens
                .get(end)
                .is_some_and(|token| matches!(token.text(self.src), "," | ";"));
            let width = self.span_width(i, end) + usize::from(separator);
            if self.line_len + space + width <= limit {
                return Some(false);
            }
            let hanging = self.hanging_end(i, end);
            let below = if hanging < end {
                self.span_width(i, hanging)
            } else {
                width
            };
            if assigned && self.closing_pattern(i, end).is_some() {
                return Some(false);
            }
            // An object initializer moves below its expression instead.
            let moves_brace = self.layout.match_close[end - 1] != usize::MAX
                && self.layout.moved_brace[self.layout.match_close[end - 1]];
            let breakable = if arm {
                self.breaks_inside(i, end)
            } else {
                (i + 1..end).any(|j| {
                    self.layout.wrap_candidate[j]
                        || matches!(self.tokens[j].text(self.src), "(" | "[" | "{" | "?")
                })
            };
            // The value of a switch arm only moves when it cannot be broken itself.
            if !moves_brace
                && !(arm && breakable)
                && self.fits_below(i, below, limit)
                && (!breakable || self.prefers_line_below(i, end, width, limit))
            {
                return Some(true);
            }
            return (arm || breakable).then_some(false);
        }
        None
    }

    /// Whether the value `start..end` of a switch arm is a list, call, chain or operator
    /// expression, which ReSharper breaks in place.
    fn breaks_inside(&self, start: usize, end: usize) -> bool {
        let level = self.layout.enclosing_open[start];
        let expressions = &self.layout.expressions;
        self.trailing_call(start, end).is_some()
            || self.tokens[start].ast.paren == ParenKind::Tuple
            || matches!(self.tokens[end - 1].text(self.src), "]" | "}")
            || (start + 1..end).any(|j| {
                self.layout.enclosing_open[j] == level
                    && (expressions.conditional[j].is_some()
                        || (expressions.binary_operator[j]
                            && self.tokens[j].ast.operator != OperatorKind::UnaryPrefix
                            && self.layout.space_before[j])
                        || (matches!(self.tokens[j].text(self.src), "." | "?.")
                            && self.layout.wrap_candidate[j]
                            && !expressions.plain_dot[j]))
            })
    }

    /// Whether the breakable value `start..end` moves below its `=` rather than being broken.
    /// ReSharper weighs both layouts; the thresholds are measured with the CLI.
    fn prefers_line_below(&self, start: usize, end: usize, width: usize, limit: usize) -> bool {
        /// Shortest `name =` behind which a conditional moves down.
        const CONDITIONAL_HEAD: i32 = 17;
        /// Columns a moved value has to leave free.
        const MARGIN: usize = 30;

        if self.starts_frame(start, FrameKind::Conditional) {
            let head = i32::try_from(self.line_len).unwrap_or(i32::MAX) - self.cur_line_column;
            return head >= CONDITIONAL_HEAD;
        }
        let chops_arguments = self.trailing_call(start, end).is_some_and(|call| {
            self.group_element_count(call) > 1
                && self
                    .group_spec(call)
                    .is_some_and(|spec| spec.style != WrapStyle::WrapIfLong && spec.after_lpar)
        });
        if chops_arguments {
            return width <= limit * 11 / 20;
        }
        width + MARGIN <= limit
    }

    /// The `(` of the call that the expression `start..end` consists of, when its arguments
    /// come last.
    fn trailing_call(&self, start: usize, end: usize) -> Option<usize> {
        let close = end.checked_sub(1)?;
        let open = self.layout.match_close[close];
        if self.tokens[close].text(self.src) != ")"
            || open == usize::MAX
            || self.tokens[open].ast.paren != ParenKind::ArgumentList
            || open + 1 == close
        {
            return None;
        }
        let level = self.layout.enclosing_open[start];
        (start..open)
            .all(|j| {
                self.layout.enclosing_open[j] != level
                    || !(self.layout.expressions.binary_operator[j]
                        || self.layout.expressions.conditional[j].is_some())
            })
            .then_some(open)
    }

    /// Break decision before a binary operator or the `?`/`:` of a conditional, for the
    /// `chop_if_long` styles: the whole expression is broken or none of it.
    fn operator_break(&self, i: usize) -> Option<bool> {
        let wrap = &self.options.wrap;
        let limit = self.wrap_limit()?;
        if self.layout.inside_inline[i] {
            return None;
        }
        let expressions = &self.layout.expressions;
        if let Some(colon) = i.checked_sub(1)
            && self.tokens[colon].text(self.src) == ":"
            && let Some((_, end, true)) = expressions.conditional[colon]
            && self.starts_frame(i, FrameKind::Conditional)
        {
            // A ladder that does not fit moves its next rung below the colon.
            let space = usize::from(self.layout.space_before[i]);
            let comma = self
                .tokens
                .get(end)
                .is_some_and(|token| token.text(self.src) == ",");
            let width = space + self.span_width(i, end) + usize::from(comma);
            return Some(self.stays_on_one_line(i, end) && self.line_len + width > limit);
        }
        let ternary = if wrap.before_ternary_opsigns {
            i
        } else {
            i.checked_sub(1)?
        };
        let (start, end) = if let Some((start, end, ladder)) = expressions.conditional[ternary] {
            if ladder {
                return Some(false);
            }
            (start, end)
        } else if wrap.chained_binary_expressions == WrapStyle::ChopIfLong {
            // The operator that carries the break is this one or the one just written.
            let operator = if wrap.before_binary_opsign {
                i
            } else {
                i.checked_sub(1)?
            };
            if !expressions.binary_operator[operator] {
                return None;
            }
            expressions.binary_chain[operator]
        } else {
            return None;
        };
        if self.line_start.is_some_and(|line| line > start) {
            // The expression already spans lines; its own rule breaks the rest.
            return Some(false);
        }
        // The closers behind the expression stay on its last line.
        let mut end = end;
        while end < self.tokens.len()
            && matches!(self.tokens[end].text(self.src), ")" | "]")
            && !self.hangs(end)
            && self.tokens[end].gap.newlines == 0
        {
            end += 1;
        }
        if self
            .tokens
            .get(end)
            .is_some_and(|token| matches!(token.text(self.src), "," | ";"))
        {
            end += 1;
        }
        let column = self.line_len.saturating_sub(self.span_width(start, i));
        Some(column + self.span_width_first_line(start, end) > limit)
    }

    /// Whether token `i` sits inside an initializer body but does not start one of its
    /// elements.
    fn inside_initializer_element(&self, i: usize) -> bool {
        let open = self.layout.enclosing_open[i];
        if open == usize::MAX || self.tokens[open].ast.brace != BraceKind::Initializer {
            return false;
        }
        self.prev_code(i).is_some_and(|prev| {
            prev != open
                && !(self.tokens[prev].text(self.src) == ","
                    && self.layout.enclosing_open[prev] == open)
        })
    }

    fn is_continuation(&self, i: usize) -> bool {
        if i == 0 {
            return false;
        }
        // Comments and directives do not interrupt a continued expression; look through them
        // so a base list or argument list keeps its continuation indentation.
        let mut p = i - 1;
        while p > 0 && self.tokens[p].is_trivia() {
            p -= 1;
        }
        let prev = &self.tokens[p];
        let cur = &self.tokens[i];
        let pt = prev.text(self.src);
        let ct = cur.text(self.src);

        if prev.is_trivia() || cur.is_trivia() {
            return false;
        }
        if ct == "=>" {
            // `#else` may put another expression body after a finished one.
            return true;
        }
        if pt == "{" {
            return false;
        }
        if pt == ";" {
            if prev.ast.semicolon == SemicolonKind::ForStatement {
                // A broken `for` header continues on the next line.
                return true;
            }
            return false;
        }
        if pt == "}" {
            // Braces that close a pattern, initializer or switch expression are part of the
            // surrounding expression, so the next line still continues it.
            if !matches!(
                prev.ast.brace,
                BraceKind::Pattern | BraceKind::Initializer | BraceKind::SwitchExpression
            ) {
                return false;
            }
        }
        if pt == ":" {
            return matches!(
                prev.ast.colon,
                ColonKind::Ternary
                    | ColonKind::BaseList
                    | ColonKind::Constraint
                    | ColonKind::ConstructorInitializer
                    | ColonKind::NamedArgument
            );
        }
        if pt == "," {
            // Commas inside argument/parameter lists do continue the expression; commas in
            // switch expressions / enum bodies start a new sibling item instead.
            return matches!(
                prev.ast.comma,
                CommaKind::ArgumentList
                    | CommaKind::ParameterList
                    | CommaKind::AttributeArguments
                    | CommaKind::Tuple
                    | CommaKind::CollectionExpression
                    | CommaKind::BaseList
                    | CommaKind::Constraints
                    | CommaKind::VariableDeclaration
                    | CommaKind::TypeArguments
                    | CommaKind::TypeParameters
                    | CommaKind::Other
            );
        }
        if matches!(ct, "}" | "{" | "else" | "catch" | "finally") {
            return false;
        }
        if ct == "while" && pt == "}" {
            return false;
        }
        if prev.ast.bracket == BracketKind::Attribute {
            return false;
        }
        if self.is_case_label(i) {
            return false;
        }
        true
    }

    fn is_case_label(&self, i: usize) -> bool {
        let token = &self.tokens[i];
        let text = token.text(self.src);
        if text == "case" {
            if i > 0 && self.tokens[i - 1].text(self.src) == "goto" {
                return false;
            }
            return true;
        }
        if text == "default" {
            let Some(next) = self.next_code(i) else {
                return false;
            };
            if self.tokens[next].text(self.src) != ":" {
                return false;
            }
            if self.tokens[next].ast.colon == ColonKind::SwitchLabel {
                return true;
            }
            return self
                .stack
                .last()
                .is_some_and(|frame| frame.kind == BraceKind::SwitchStatement);
        }
        false
    }

    fn is_statement_label(&self, i: usize) -> bool {
        let token = &self.tokens[i];
        if token.kind != TokenKind::Ident {
            return false;
        }
        let Some(next) = self.next_code(i) else {
            return false;
        };
        self.tokens[next].text(self.src) == ":" && self.tokens[next].ast.colon == ColonKind::Label
    }

    fn next_code(&self, i: usize) -> Option<usize> {
        (i + 1..self.tokens.len()).find(|&j| !self.tokens[j].is_trivia())
    }

    /// Previous non-trivia token index.
    fn prev_code(&self, i: usize) -> Option<usize> {
        (0..i).rev().find(|&j| !self.tokens[j].is_trivia())
    }

    /// Wrapping policy for the list delimited by `open`, if it is a list we wrap.
    fn group_spec(&self, open: usize) -> Option<GroupSpec> {
        let wrap = &self.options.wrap;
        let token = &self.tokens[open];
        let spec = |style: WrapStyle, max_on_line: Option<usize>, after_lpar, before_rpar| {
            Some(GroupSpec {
                style,
                max_on_line,
                after_lpar,
                before_rpar,
                before_comma: wrap.before_comma,
                keeps_simple_inline: false,
            })
        };
        match token.text(self.src) {
            "(" if expr::is_statement_header(self.src, self.tokens, open)
                || (open > 0 && self.tokens[open - 1].text(self.src) == "nameof") =>
            {
                None
            }
            "(" => match token.ast.paren {
                ParenKind::ArgumentList | ParenKind::AttributeArguments => spec(
                    wrap.arguments,
                    wrap.max_arguments_on_line,
                    wrap.after_invocation_lpar,
                    wrap.before_invocation_rpar,
                ),
                ParenKind::ParameterList | ParenKind::BracketedParameterList => spec(
                    wrap.parameters,
                    wrap.max_formal_parameters_on_line,
                    wrap.after_declaration_lpar,
                    wrap.before_declaration_rpar,
                ),
                ParenKind::PrimaryConstructorParameterList => spec(
                    wrap.primary_constructor_parameters,
                    wrap.max_primary_constructor_parameters_on_line,
                    wrap.after_primary_constructor_declaration_lpar || wrap.after_declaration_lpar,
                    wrap.before_primary_constructor_declaration_rpar
                        || wrap.before_declaration_rpar,
                ),
                // A `for` header is chopped at its semicolons, not at commas.
                ParenKind::For => spec(
                    if wrap.for_header == WrapStyle::ChopAlways {
                        WrapStyle::ChopAlways
                    } else {
                        WrapStyle::ChopIfLong
                    },
                    None,
                    false,
                    false,
                ),
                _ => None,
            },
            "{" => match token.ast.brace {
                BraceKind::Initializer => {
                    let array = self
                        .prev_code(open)
                        .is_some_and(|p| self.tokens[p].text(self.src) == "]");
                    let mut spec = if array {
                        spec(
                            wrap.array_initializer,
                            wrap.max_array_initializer_elements_on_line,
                            false,
                            false,
                        )
                    } else {
                        spec(
                            wrap.object_initializer,
                            wrap.max_initializer_elements_on_line,
                            false,
                            false,
                        )
                    };
                    if let Some(spec) = spec.as_mut() {
                        spec.keeps_simple_inline = true;
                    }
                    spec
                }
                BraceKind::EnumBody => spec(
                    wrap.enum_declaration,
                    wrap.max_enum_members_on_line,
                    false,
                    false,
                ),
                BraceKind::SwitchExpression => {
                    let mut spec = spec(wrap.switch_expression, None, false, false);
                    if let Some(spec) = spec.as_mut() {
                        spec.keeps_simple_inline = true;
                    }
                    spec
                }
                BraceKind::Pattern => {
                    let mut spec = spec(wrap.property_pattern, None, false, false);
                    if let Some(spec) = spec.as_mut() {
                        spec.keeps_simple_inline = true;
                    }
                    spec
                }
                _ => None,
            },
            "[" => match token.ast.bracket {
                BracketKind::CollectionExpression | BracketKind::ListPattern => {
                    let mut spec = spec(wrap.list_pattern, None, false, false);
                    if let Some(spec) = spec.as_mut() {
                        spec.keeps_simple_inline = true;
                    }
                    spec
                }
                _ => None,
            },
            _ => None,
        }
    }

    /// Column of the braces at `i` that belong to an argument of the call opened at `open`.
    fn argument_block_indent(&self, i: usize, open: usize, paren: &ParenFrame) -> i32 {
        // The braces of an argument that is a broken chain itself belong to that chain.
        if self
            .open_frame(FrameKind::Chain)
            .is_some_and(|frame| frame.broken && frame.level == open)
        {
            return self.effective_indent(i);
        }
        if self.list_has_break(open) || self.overflows_behind(i, open, paren) {
            return paren.indent + self.wrap_columns();
        }
        // Otherwise the braces hug the call and line up with its line, unless an expression
        // around it goes on below.
        let mut operand = false;
        for frame in self.open_frames.iter().rev() {
            match frame.kind {
                _ if frame.line != self.line => break,
                FrameKind::Chain | FrameKind::Binary if frame.broken => return paren.indent,
                FrameKind::Header | FrameKind::List => return paren.indent,
                FrameKind::Binary => operand = true,
                _ => {}
            }
        }
        if operand {
            self.cur_line_column
        } else {
            paren.indent
        }
    }

    /// Whether an operand that is a chain of tighter operators itself moves below the operator
    /// in front of it, because it does not fit behind it.
    fn nested_operand_break(&self, i: usize) -> bool {
        let expressions = &self.layout.expressions;
        if i == 0
            || self.options.wrap.before_binary_opsign
            || !expressions.binary_operator[i - 1]
            || !self.layout.wrap_candidate[i]
            || self.layout.inside_inline[i]
        {
            return false;
        }
        let Some(limit) = self.wrap_limit() else {
            return false;
        };
        expressions.frames[self.next_frame..]
            .iter()
            .take_while(|frame| frame.start <= i)
            .find(|frame| frame.start == i && frame.kind == FrameKind::Binary)
            .is_some_and(|frame| {
                // Closers and a trailing comment stay on the line of the operand.
                let mut end = frame.end;
                while self.tokens.get(end).is_some_and(|token| {
                    token.gap.newlines == 0
                        && (token.kind.is_comment()
                            || matches!(token.text(self.src), ")" | "]" | "," | ";"))
                }) {
                    end += 1;
                }
                self.line_len + 1 + self.span_width_first_line(i, end) > limit
            })
    }

    /// Whether the argument at `i` moves below the `},` of an expanded argument in front of it,
    /// because it does not fit behind the comma.
    fn breaks_behind_block(&self, i: usize) -> bool {
        let Some(limit) = self.wrap_limit() else {
            return false;
        };
        let open = self.layout.enclosing_open[i];
        if i < 2
            || open == usize::MAX
            || self.tokens[open].ast.paren != ParenKind::ArgumentList
            || self.tokens[i - 1].text(self.src) != ","
            || self.tokens[i - 2].text(self.src) != "}"
            || self.layout.enclosing_open[i - 1] != open
            || self.layout.inside_inline[i - 2]
        {
            return false;
        }
        let end = (i..self.tokens.len())
            .find(|&j| {
                j == self.layout.match_close[open]
                    || (self.layout.enclosing_open[j] == open
                        && self.tokens[j].text(self.src) == ","
                        && !self.layout.inside_generics[j])
            })
            .unwrap_or(i);
        self.line_len + 1 + self.span_width_first_line(i, end) + 1 > limit
    }

    /// Whether the arguments behind the braces at `i` do not fit on the line of the `}`, so
    /// that the list is going to be broken there.
    fn overflows_behind(&self, i: usize, open: usize, paren: &ParenFrame) -> bool {
        let (brace, close) = (self.layout.match_close[i], self.layout.match_close[open]);
        let Some(limit) = self.wrap_limit() else {
            return false;
        };
        brace != usize::MAX
            && close != usize::MAX
            && self.tokens[brace + 1].text(self.src) == ","
            && usize::try_from(paren.indent).unwrap_or(0)
                + self.span_width_first_line(brace, close + 1)
                > limit
    }

    /// Whether a line break separates the elements of the list opened at `open`, or its last
    /// element from the closing delimiter.
    fn list_has_break(&self, open: usize) -> bool {
        if self.group_spec(open).is_some_and(|spec| spec.before_rpar)
            || self.group_chop[open] == Some(true)
        {
            return true;
        }
        let close = self.layout.match_close[open];
        close != usize::MAX
            && (open + 1..=close).any(|j| {
                self.layout.enclosing_open[j] == open
                    && self.tokens[j].gap.newlines > 0
                    && self.prev_code(j).is_some_and(|prev| {
                        j == close
                            || prev == open
                            || (self.tokens[prev].text(self.src) == ","
                                && !self.layout.inside_generics[prev])
                    })
            })
    }

    /// Whether the only argument of the call opened at `open` is a lambda. ReSharper keeps
    /// its head next to the parenthesis.
    fn holds_single_lambda(&self, open: usize) -> bool {
        let close = self.layout.match_close[open];
        if close == usize::MAX || self.tokens[open].ast.paren != ParenKind::ArgumentList {
            return false;
        }
        let mut lambda = false;
        for j in open + 1..close {
            if self.layout.enclosing_open[j] != open || self.layout.inside_generics[j] {
                continue;
            }
            match self.tokens[j].text(self.src) {
                "," => return false,
                "=>" => lambda = true,
                ":" if self.tokens[j].ast.colon == ColonKind::NamedArgument => return false,
                _ if self.tokens[j].is_trivia() => return false,
                _ => {}
            }
        }
        lambda
    }

    /// Whether the break between a binary operator and its operand `j` is removed, because
    /// operators start lines and the expression does not span any others.
    fn joins_operand(&self, j: usize) -> bool {
        let wrap = &self.options.wrap;
        let expressions = &self.layout.expressions;
        wrap.enabled
            && wrap.before_binary_opsign
            && wrap.chained_binary_expressions == WrapStyle::ChopIfLong
            && j > 0
            && expressions.binary_operator[j - 1]
            && !expressions.multiline_binary[j - 1]
    }

    /// Whether the author's line break before `j` survives: breaks inside a body that is
    /// joined onto one line do not.
    fn source_break(&self, j: usize) -> bool {
        self.tokens[j].gap.newlines > 0
            && !self.joins_operand(j)
            && !self.layout.inside_inline[j]
            && !(self.layout.brace_inline[j]
                && matches!(
                    self.tokens[j].ast.brace_owner,
                    BraceOwner::Lambda | BraceOwner::AnonymousMethod
                ))
    }

    /// Whether a comment sits directly in the delimiters `open..close`.
    fn holds_comment(&self, open: usize, close: usize) -> bool {
        (open + 1..close)
            .any(|j| self.layout.enclosing_open[j] == open && self.tokens[j].kind.is_comment())
    }

    /// Decide, when the opener has been written, whether this group is chopped.
    fn decide_chop(&mut self, open: usize) {
        let Some(spec) = self.group_spec(open) else {
            return;
        };
        let close = self.layout.match_close[open];
        if close == usize::MAX {
            return;
        }
        let has_separator = (open + 1..close).any(|j| {
            self.tokens[j].text(self.src) == ","
                && self.layout.enclosing_open[j] == open
                && !self.layout.inside_generics[j]
        });
        let lambda_only = self.holds_single_lambda(open);
        // A break of the group's *own* elements (a comma or the closing delimiter on its own
        // line, not a break inside a nested construct) means the author already chopped it.
        // The list is chopped when a break sits at one of *its own* separator positions: right
        // after the `(`, after a top-level comma, or before the `)`. A break inside a single
        // element (a lambda body, a nested initializer) is not a chopped list.
        let multiline = !lambda_only
            && (open + 1..=close).any(|j| {
                self.tokens[j].gap.newlines > 0
                    && self.layout.enclosing_open[j] == open
                    && ((j == close && has_separator)
                        || j == open + 1
                        || self.prev_code(j).is_some_and(|prev| {
                            prev == open
                                || (self.tokens[prev].text(self.src) == ","
                                    && self.layout.enclosing_open[prev] == open
                                    && !self.layout.inside_generics[prev])
                        }))
            });
        // Measure how far the list would reach on the opener's line: stop where a line break
        // already exists, otherwise a nested construct that must span lines would make every
        // enclosing list look too long and chop it.
        let width: usize = (open + 1..=close)
            .take_while(|&j| !self.source_break(j))
            .map(|j| {
                let len = self.tokens[j].text(self.src).chars().count();
                len + usize::from(self.layout.space_before[j])
            })
            .sum();
        // With a single element there is no comma to chop at, so wrapping inside the
        // delimiters would only move one argument: ReSharper leaves such a line long.
        let separator = usize::from(
            self.tokens
                .get(close + 1)
                .is_some_and(|token| matches!(token.text(self.src), ";" | ",")),
        );
        let too_long = self
            .wrap_limit()
            .is_some_and(|limit| self.line_len + width + separator > limit)
            && has_separator;
        // An argument list whose content spans lines is chopped even when none of its own
        // separators is broken. Without a comma that only moves the argument below the `(`.
        let multiline_argument = spec.style == WrapStyle::ChopIfLong
            && matches!(
                self.tokens[open].ast.paren,
                ParenKind::ArgumentList | ParenKind::AttributeArguments
            )
            && !lambda_only
            && self.next_code(open).is_some_and(|first| first < close)
            && (has_separator || spec.after_lpar)
            && (open + 1..=close)
                .any(|j| self.source_break(j) || self.tokens[j].text(self.src).contains('\n'));
        // The header of a `for` statement is broken at every semicolon or at none.
        let broken_header = self.tokens[open].ast.paren == ParenKind::For
            && (open + 1..close).any(|j| self.tokens[j].gap.newlines > 0);
        let chop = match spec.style {
            WrapStyle::WrapIfLong => false,
            WrapStyle::ChopAlways if spec.keeps_simple_inline => multiline || too_long,
            WrapStyle::ChopAlways => true,
            WrapStyle::ChopIfLong => multiline || too_long || multiline_argument || broken_header,
        };
        // Primary constructors are chopped around an expanded attribute in every style.
        let primary = self.tokens[open].ast.paren == ParenKind::PrimaryConstructorParameterList;
        let expanded = (primary || spec.style == WrapStyle::ChopIfLong)
            && !self.tokens[open].ast.lambda_parameter_list
            && self.parameters_expanded(open);
        if primary && expanded {
            self.group_chop[open] = Some(true);
            self.group_open_break[open] = true;
            return;
        }
        // A comment next to a single argument keeps it on the line of the `(`.
        let chop = expanded || chop && (has_separator || !self.holds_comment(open, close));
        self.group_chop[open] = Some(chop);
        if let Some(max) = spec.max_on_line {
            // ReSharper only applies the element limit of an initializer, pattern or switch
            // body while it is re-flowing it; with `keep_existing_*_arrangement` on (the
            // default) the author's element grouping survives.
            let elements = self.group_element_count(open);
            self.group_open_break[open] = elements > max && self.max_on_line_applies(open);
        }
    }

    /// Whether the `max_*_elements_on_line` limit of this group is enforced while its
    /// arrangement is kept.
    fn max_on_line_applies(&self, open: usize) -> bool {
        let keep = &self.options.keep;
        match self.tokens[open].ast.brace {
            BraceKind::Initializer => !keep.initializer_arrangement,
            BraceKind::Pattern => !keep.property_patterns_arrangement,
            BraceKind::SwitchExpression => !keep.switch_expression_arrangement,
            _ => match self.tokens[open].ast.bracket {
                BracketKind::ListPattern | BracketKind::CollectionExpression => {
                    !keep.list_patterns_arrangement
                }
                _ => true,
            },
        }
    }

    /// Number of elements in the list delimited by `open`.
    fn group_element_count(&self, open: usize) -> usize {
        let close = self.layout.match_close[open];
        if close == usize::MAX {
            return 0;
        }
        let commas = (open + 1..close)
            .filter(|&j| {
                self.layout.enclosing_open[j] == open && self.tokens[j].text(self.src) == ","
            })
            .count();
        if self.prev_code(close) == Some(open) {
            0
        } else {
            commas + 1
        }
    }

    /// Whether the base list introduced by the `:` at `colon` is chopped one entry per line.
    fn decide_base_chop(&self, colon: usize) -> bool {
        let style = self.options.wrap.extends_list;
        if style == WrapStyle::ChopAlways {
            return true;
        }
        if style == WrapStyle::WrapIfLong {
            return false;
        }
        // A base list moved onto a line of its own, or chopped next to a colon that starts
        // its line, is measured from the colon: ReSharper keeps the entries on that line
        // when they fit and puts every entry on its own line when they do not.
        let end = self.base_list_end(colon);
        if self.base_colon_break[colon] {
            return self.too_long_between(colon + 1, end);
        }
        let multiline = (colon + 1..end).any(|j| self.tokens[j].gap.newlines > 0);
        multiline || self.too_long_between(colon + 1, end)
    }

    /// First token after the base list introduced by `colon` (its `{`, `where` or `;`).
    fn base_list_end(&self, colon: usize) -> usize {
        let mut depth = 0i32;
        for j in colon + 1..self.tokens.len() {
            let text = self.tokens[j].text(self.src);
            match text {
                "(" | "[" => depth += 1,
                ")" | "]" => depth -= 1,
                "{" | "}" | ";" | "where" if depth <= 0 => return j,
                _ => {}
            }
        }
        self.tokens.len()
    }

    /// Width of the tokens `from..to` including the spaces the emitter inserts.
    fn span_width(&self, from: usize, to: usize) -> usize {
        (from..to)
            .map(|j| {
                let len = self.tokens[j].text(self.src).chars().count();
                len + usize::from(j > from && self.layout.space_before[j])
            })
            .sum()
    }

    /// Width of `from..to` as far as it reaches on one line: the run ends at the first token
    /// that already starts a new line. A nested construct that must span lines therefore does
    /// not make an enclosing list look longer than its first line.
    fn span_width_first_line(&self, from: usize, to: usize) -> usize {
        let mut width = 0;
        for j in from..to {
            // An expanded lambda body starts on the next line.
            let body = self.tokens[j].text(self.src) == "{"
                && matches!(
                    self.tokens[j].ast.brace_owner,
                    BraceOwner::Lambda | BraceOwner::AnonymousMethod
                )
                && !self.layout.brace_inline[j];
            // The head of a lone lambda joins the `(`.
            let joined = j > 0
                && self.tokens[j - 1].text(self.src) == "("
                && self.holds_single_lambda(j - 1);
            if j > from && ((self.tokens[j].gap.newlines > 0 && !joined) || body) {
                break;
            }
            if j > from && self.layout.space_before[j] {
                width += 1;
            }
            let text = self.tokens[j].text(self.src);
            if let Some(end) = text.find(['\r', '\n']) {
                width += text[..end].chars().count();
                break;
            }
            width += text.chars().count();
        }
        width
    }

    /// Whether the declaration whose base list starts at `colon` has a primary constructor.
    fn primary_ctor(&self, colon: usize) -> bool {
        let Some(prev) = self.prev_code(colon) else {
            return false;
        };
        if self.tokens[prev].text(self.src) != ")" {
            return false;
        }
        let open = self.layout.match_close[prev];
        open != usize::MAX
            && self.tokens[open].ast.paren == ParenKind::PrimaryConstructorParameterList
    }

    /// Break right after the `(` of a call/declaration whose argument list does not fit.
    ///
    /// `wrap_after_invocation_lpar` (and its declaration counterparts) makes the opener
    /// stand alone as soon as its list has to wrap, even in fill mode.
    fn lpar_break(&self, i: usize) -> Option<bool> {
        let prev = self.prev_code(i)?;
        if prev + 1 != i || self.tokens[prev].text(self.src) != "(" {
            return None;
        }
        let spec = self.group_spec(prev)?;
        if !spec.after_lpar || self.group_chop[prev] == Some(true) || self.group_open_break[prev] {
            return None;
        }
        let close = self.layout.match_close[prev];
        if close == usize::MAX || self.layout.inside_inline[i] || self.holds_single_lambda(prev) {
            return Some(false);
        }
        if self.holds_comment(prev, close)
            && !(prev + 1..close).any(|j| {
                self.tokens[j].text(self.src) == "," && self.layout.enclosing_open[j] == prev
            })
        {
            return Some(false);
        }
        let limit = self.wrap_limit()?;
        let width = self.span_width_first_line(prev + 1, close + 1);
        let space = usize::from(self.layout.space_before[i]);
        Some(self.line_len + space + width > limit)
    }

    /// Break before the `)` of a call/declaration whose list already wrapped.
    fn rpar_break(&self, i: usize) -> Option<bool> {
        let token = &self.tokens[i];
        if token.text(self.src) != ")" {
            return None;
        }
        let open = self.layout.match_close[i];
        if open == usize::MAX {
            return None;
        }
        let spec = self.group_spec(open)?;
        if !spec.before_rpar || self.group_chop[open] == Some(true) || self.group_open_break[open] {
            return None;
        }
        let mut tail = i;
        while self.tokens.get(tail).is_some_and(|token| {
            (tail == i || token.gap.newlines == 0)
                && matches!(token.text(self.src), ")" | "]" | ";" | ",")
        }) {
            tail += 1;
        }
        let overflows = self.hangs(i)
            && self
                .wrap_limit()
                .is_some_and(|limit| self.line_len + self.span_width_first_line(i, tail) > limit);
        Some(self.wrapped_inside[open] || overflows)
    }

    /// Break decision for the `where` that starts a type-parameter constraint clause.
    ///
    /// A constraint clause wraps as a whole: ReSharper first moves the entire `where …`
    /// run to its own line, then wraps inside it at the constraint commas.
    fn constraint_break(&self, i: usize) -> Option<bool> {
        let token = &self.tokens[i];
        if token.text(self.src) != "where" || !token.ast.has(flags::CONSTRAINT) {
            return None;
        }
        if self.layout.inside_inline[i] {
            return Some(false);
        }
        let limit = self.wrap_limit()?;
        let mut end = i;
        while end < self.tokens.len() {
            if matches!(self.tokens[end].text(self.src), "{" | "}" | ";") {
                break;
            }
            end += 1;
        }
        let width = self.span_width(i, end);
        let space = usize::from(self.layout.space_before[i]);
        Some(self.line_len + space + width > limit)
    }

    /// End of the first entry of the base list introduced by `colon` (past its comma).
    fn first_base_entry_end(&self, colon: usize) -> usize {
        let end = self.base_list_end(colon);
        (colon + 1..end)
            .find(|&j| {
                self.tokens[j].text(self.src) == ","
                    && self.tokens[j].ast.comma == CommaKind::BaseList
            })
            .map_or(end, |j| j + 1)
    }

    /// Whether `from..to` fits on the current line, counting the space before `from`.
    fn fits_on_line(&self, from: usize, to: usize) -> bool {
        let Some(limit) = self.wrap_limit() else {
            return true;
        };
        let space = usize::from(self.layout.space_before[from]);
        self.line_len + space + self.span_width(from, to) <= limit
    }

    /// Break before the declared name of a type declaration.
    ///
    /// ReSharper moves the name onto a continuation line when the name and everything that
    /// has to stay on its line does not fit. The measured run stops at the first part that
    /// wraps on its own: a primary constructor parameter list, a base list (up to its first
    /// entry) or a constraint clause.
    fn type_name_break(&self, i: usize) -> Option<bool> {
        if !self.tokens[i].ast.type_name || self.layout.inside_inline[i] {
            return None;
        }
        let mut end = i + 1;
        while end < self.tokens.len() {
            let text = self.tokens[end].text(self.src);
            if text == "("
                && self.tokens[end].ast.paren == ParenKind::PrimaryConstructorParameterList
            {
                break;
            }
            if text == ":" && self.tokens[end].ast.colon == ColonKind::BaseList {
                // In `chop_always` the first entry can move below the colon, so only the
                // name and the colon have to fit.
                end = if self.options.wrap.extends_list == WrapStyle::ChopAlways {
                    end + 1
                } else {
                    self.first_base_entry_end(end)
                };
                break;
            }
            if matches!(text, "{" | "}" | ";" | "where") {
                break;
            }
            end += 1;
        }
        Some(
            !self.fits_on_line(i, end)
                // Moving the name down only helps when the line it moves to can hold the
                // same run; a first entry that does not fit anywhere keeps the name up.
                && self.fits_at_continuation(i, end),
        )
    }

    /// Whether `from..to` fits on a continuation line.
    fn fits_at_continuation(&self, from: usize, to: usize) -> bool {
        let Some(limit) = self.wrap_limit() else {
            return true;
        };
        let base = self
            .stack
            .last()
            .map(|frame| frame.case_indent.unwrap_or(frame.content_indent))
            .unwrap_or(0);
        let width = i32::try_from(self.span_width(from, to)).unwrap_or(i32::MAX);
        let limit = i32::try_from(limit).unwrap_or(i32::MAX);
        base.saturating_add(self.wrap_columns())
            .saturating_add(width)
            <= limit
    }

    /// Break decision for the `:` of a base list and for the token following it.
    ///
    /// Besides the entry commas, a base list breaks either before its colon (the colon then
    /// starts a continuation line) or right after it. ReSharper moves the colon down for a
    /// primary constructor whose parameter list was chopped, and honours
    /// `wrap_before_extends_colon` for other declarations; the flag reverses the choice for
    /// a chopped primary constructor.
    fn extends_break(&self, i: usize) -> Option<bool> {
        let token = &self.tokens[i];
        let ct = token.text(self.src);
        let colon = if ct == ":" && token.ast.colon == ColonKind::BaseList {
            i
        } else {
            let prev = self.prev_code(i)?;
            let pt = self.tokens[prev].text(self.src);
            if pt != ":" || self.tokens[prev].ast.colon != ColonKind::BaseList {
                return None;
            }
            prev
        };
        if self.layout.inside_inline[i] {
            return Some(false);
        }
        let style = self.options.wrap.extends_list;
        let before_extends_colon = self.options.wrap.before_extends_colon;
        if ct == ":" {
            let primary = self.primary_ctor(colon);
            return Some(match style {
                WrapStyle::ChopAlways => {
                    primary
                        && !self.base_colon_break[colon]
                        && !self.fits_on_line(colon, self.first_base_entry_end(colon))
                }
                _ => {
                    // Moving the colon to its own line only helps when the whole list fits
                    // there; otherwise the list keeps wrapping at its commas.
                    let move_colon = if primary {
                        if before_extends_colon {
                            // The flag reverses the choice for a chopped primary constructor:
                            // the colon only moves when the first entry does not fit.
                            !self.fits_on_line(colon, self.first_base_entry_end(colon))
                        } else {
                            !self.fits_on_line(colon, self.base_list_end(colon))
                        }
                    } else {
                        before_extends_colon && !self.fits_on_line(colon, self.base_list_end(colon))
                    };
                    move_colon && !self.fits_on_line(colon, self.base_list_end(colon))
                }
            });
        }
        if self.base_colon_break[colon] {
            return Some(false);
        }
        let first_end = self.first_base_entry_end(colon);
        Some(match style {
            WrapStyle::ChopAlways => !self.fits_on_line(i, first_end),
            WrapStyle::ChopIfLong => {
                self.base_chop[colon] == Some(true) && !self.fits_on_line(i, first_end)
            }
            WrapStyle::WrapIfLong => {
                // Breaking after the colon only helps when the base list still overflows a
                // line of its own; otherwise ReSharper keeps it in place and wraps at the
                // commas.
                let Some(limit) = self.wrap_limit() else {
                    return Some(false);
                };
                let base = self
                    .stack
                    .last()
                    .map(|frame| frame.case_indent.unwrap_or(frame.content_indent))
                    .unwrap_or(0);
                let limit = i32::try_from(limit).unwrap_or(i32::MAX);
                let width = i32::try_from(self.span_width(colon, self.base_list_end(colon)))
                    .unwrap_or(i32::MAX);
                let fits_alone = base
                    .saturating_add(self.wrap_columns())
                    .saturating_add(width)
                    <= limit;
                !fits_alone && !before_extends_colon
            }
        })
    }

    /// Whether the tokens `from..to` still fit on the current line.
    fn too_long_between(&self, from: usize, to: usize) -> bool {
        let Some(limit) = self.wrap_limit() else {
            return false;
        };
        let width: usize = (from..to)
            .map(|j| {
                let len = self.tokens[j].text(self.src).chars().count();
                len + usize::from(self.layout.space_before[j])
            })
            .sum();
        self.line_len + width > limit
    }

    /// Whether the declarators of the declaration containing `comma` are chopped.
    fn decide_decl_chop(&self, comma: usize) -> bool {
        let style = self.options.wrap.multiple_declaration;
        if style == WrapStyle::ChopAlways {
            return true;
        }
        let Some(end) = self.declaration_end(comma) else {
            return false;
        };
        let too_long = self.too_long_between(comma + 1, end + 1);
        if style == WrapStyle::WrapIfLong {
            return too_long;
        }
        let multiline = (comma + 1..end).any(|j| self.tokens[j].gap.newlines > 0);
        multiline || too_long
    }

    /// Index of the `;` that ends the declaration containing `comma`.
    fn declaration_end(&self, comma: usize) -> Option<usize> {
        let mut depth = 0i32;
        for j in comma + 1..self.tokens.len() {
            let text = self.tokens[j].text(self.src);
            match text {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => {
                    if depth == 0 {
                        return None;
                    }
                    depth -= 1;
                }
                ";" if depth == 0 => return Some(j),
                _ => {}
            }
        }
        None
    }

    /// Forced break points inside a chopped group or a max-elements-per-line group.
    /// Whether `i` starts an operand of a compound `if`/`while`/`do` condition that
    /// `force_chop_compound_*` asks to write one per line.
    fn force_chop_operand(&self, i: usize) -> bool {
        let wrap = &self.options.wrap;
        if !(wrap.force_chop_compound_if
            || wrap.force_chop_compound_while
            || wrap.force_chop_compound_do)
        {
            return false;
        }
        let Some(prev) = self.prev_code(i) else {
            return false;
        };
        if !matches!(self.tokens[prev].text(self.src), "&&" | "||") {
            return false;
        }
        let open = self.layout.enclosing_open[i];
        if open == usize::MAX || self.tokens[open].text(self.src) != "(" {
            return false;
        }
        // `do ... while` shares the `while` paren kind; the keyword carries the flag.
        let is_do = self
            .prev_code(open)
            .is_some_and(|keyword| self.tokens[keyword].ast.do_statement);
        let enabled = match self.tokens[open].ast.paren {
            ParenKind::If => wrap.force_chop_compound_if,
            ParenKind::While if is_do => wrap.force_chop_compound_do,
            ParenKind::While => wrap.force_chop_compound_while,
            _ => false,
        };
        if !enabled {
            return false;
        }
        let close = self.layout.match_close[open];
        if close == usize::MAX {
            return false;
        }
        let mut operands = 0u32;
        let mut depth = 0i32;
        for j in open + 1..close {
            match self.tokens[j].text(self.src) {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => depth -= 1,
                "&&" | "||" if depth == 0 => operands += 1,
                _ => {}
            }
        }
        operands >= 1
    }

    fn group_break(&self, i: usize) -> bool {
        // Forced breaks of a chopped base list or multi-declarator declaration.
        if self.chop_break(i) {
            return true;
        }
        // Trivia is not an element: the break belongs to the next code token, so a trailing
        // comment stays on the line it was written on.
        if self.tokens[i].is_trivia() {
            return false;
        }
        let open = self.layout.enclosing_open[i];
        if open == usize::MAX {
            return false;
        }
        let Some(spec) = self.group_spec(open) else {
            return false;
        };
        // An initializer that is being re-flowed keeps its element limit even though its
        // braces are treated as inline.
        let limited = spec.max_on_line.is_some() && self.max_on_line_applies(open);
        if (self.layout.inside_inline[i] || self.layout.collapsed[i] || self.layout.paren_tight[i])
            && !limited
        {
            return false;
        }
        let text = self.tokens[i].text(self.src);
        let chopped = self.group_chop[open] == Some(true);
        // A `for` header is chopped at its semicolons; its commas stay put.
        let is_for = self.tokens[open].ast.paren == ParenKind::For;
        if chopped || self.group_open_break[open] {
            if i == self.layout.match_close[open] && spec.before_rpar {
                return true;
            }
            if self.prev_code(i) == Some(open) && spec.after_lpar {
                return true;
            }
        }
        let prev = self.prev_code(i);
        if let Some(prev) = prev {
            if self.tokens[prev].text(self.src) == ";" && self.layout.enclosing_open[prev] == open {
                if chopped && is_for {
                    return true;
                }
            }
        }
        if chopped && !is_for {
            // Commas inside a generic argument list separate type arguments, not elements.
            if text == "," && spec.before_comma && !self.layout.inside_generics[i] {
                return true;
            }
            if let Some(prev) = prev {
                if !spec.before_comma
                    && self.tokens[prev].text(self.src) == ","
                    && self.layout.enclosing_open[prev] == open
                    && !self.layout.inside_generics[prev]
                {
                    return true;
                }
            }
        }
        if let (Some(prev), Some(max)) = (prev, spec.max_on_line) {
            if self.tokens[prev].text(self.src) == ","
                && self.layout.enclosing_open[prev] == open
                && self.group_elems[open] >= max
                && self.max_on_line_applies(open)
            {
                return true;
            }
        }
        false
    }

    /// Forced break points of a chopped base list or multi-declarator declaration.
    fn chop_break(&self, i: usize) -> bool {
        if self.layout.inside_inline[i] {
            return false;
        }
        let before_comma = self.options.wrap.before_comma;
        if before_comma {
            if self.tokens[i].text(self.src) != "," {
                return false;
            }
            let kind = self.tokens[i].ast.comma;
            if kind == CommaKind::BaseList {
                let owner = self.layout.base_owner[i];
                if owner != usize::MAX && self.base_chop[owner] == Some(true) {
                    return true;
                }
            } else if kind == CommaKind::VariableDeclaration {
                let owner = self.layout.decl_owner[i];
                if owner != usize::MAX && self.decl_chop[owner] == Some(true) {
                    return true;
                }
            }
            return false;
        }
        let Some(prev) = self.prev_code(i) else {
            return false;
        };
        if self.tokens[prev].text(self.src) != "," {
            return false;
        }
        match self.tokens[prev].ast.comma {
            CommaKind::BaseList => {
                let owner = self.layout.base_owner[prev];
                owner != usize::MAX && self.base_chop[owner] == Some(true)
            }
            CommaKind::VariableDeclaration => {
                let owner = self.layout.decl_owner[prev];
                owner != usize::MAX && self.decl_chop[owner] == Some(true)
            }
            _ => false,
        }
    }

    /// Reset per-line element counters for every group a new line starts inside, and
    /// count the element that starts at token `i`.
    fn update_group_counts(&mut self, i: usize, newlines: u32) {
        if newlines > 0 {
            let mut open = self.layout.enclosing_open[i];
            while open != usize::MAX {
                self.group_elems[open] = 0;
                self.wrapped_inside[open] = true;
                open = self.layout.enclosing_open[open];
            }
        }
        let open = self.layout.enclosing_open[i];
        if open == usize::MAX {
            return;
        }
        let starts_element = self.prev_code(i).is_some_and(|prev| {
            prev == open
                || (self.tokens[prev].text(self.src) == ","
                    && self.layout.enclosing_open[prev] == open)
        });
        if starts_element {
            self.group_elems[open] += 1;
        }
    }

    /// Whether the declaration at `i` sits below its documentation, which other comments may
    /// follow. No blank line separates the two.
    fn follows_doc_comment(&self, i: usize) -> bool {
        !matches!(
            self.tokens[i].ast.decl_start,
            DeclKind::None | DeclKind::Namespace
        ) && self.tokens[..i]
            .iter()
            .rev()
            .take_while(|token| token.kind.is_comment())
            .any(|token| {
                token.kind == TokenKind::LineComment && token.text(self.src).starts_with("///")
            })
    }

    /// Whether the type declared at `i` follows another one in a file-scoped namespace, where
    /// `ReSharper` keeps a single blank line at most.
    fn type_in_file_scoped_namespace(&self, i: usize) -> bool {
        i > 0
            && self.tokens[i].ast.decl_start == DeclKind::Type
            && self.layout.enclosing_open[i] == usize::MAX
            && matches!(self.tokens[i - 1].text(self.src), "}" | ";")
            && self.layout.file_scoped_namespace
    }

    /// Line breaks before token `i`: the structural layout decision from
    /// [`Self::base_newlines_before`] clamped to ReSharper's blank-line limits.
    ///
    /// ReSharper's `BlankLineStage` computes `min` and `max` blank-line counts for every gap
    /// (from the option rules and the enclosing body) and clamps the gap to
    /// `[min, max]`; a minimum wins over a smaller maximum.
    fn newlines_before(&self, i: usize) -> u32 {
        let base = self.base_newlines_before(i);
        if base == 0 {
            return 0;
        }
        let (min, max) = self.blank_bounds(i);
        if self.follows_doc_comment(i) {
            return 1;
        }
        let max = if self.type_in_file_scoped_namespace(i) {
            min.max(1)
        } else {
            max.max(min)
        };
        base.max(min + 1).min(max + 1)
    }

    /// `(min, max)` blank lines ReSharper allows before token `i`.
    fn blank_bounds(&self, i: usize) -> (u32, u32) {
        let token = &self.tokens[i];
        let prev = &self.tokens[i - 1];
        let pt = prev.text(self.src);
        let ct = token.text(self.src);
        let blank_lines = &self.options.blank_lines;
        let max = self.blank_max_blanks(i);

        let near_brace = matches!(pt, "{" | "}") || ct == "}";
        // Region padding: `around_region` is a minimum, `inside_region` is exact.
        let after_region_start =
            prev.kind == TokenKind::Directive && directive_name(pt) == "region";
        if directive_name(ct) == "endregion" || after_region_start {
            let inside = blank_lines.inside_region as u32;
            if near_brace {
                // A block brace next to a region has no padding of its own.
                return (0, max);
            }
            return (inside, inside);
        }
        if directive_name(ct) == "region"
            || (prev.kind == TokenKind::Directive && directive_name(pt) == "endregion")
        {
            let around = blank_lines.around_region as u32;
            if near_brace {
                return (0, max);
            }
            return (around, max.max(around));
        }

        // Padding inside a type or namespace body is its own option, independent of the
        // near-brace removal.
        if self.in_declaration_body() && (pt == "{" || ct == "}") {
            let inside = match self.stack.last().map(|frame| frame.kind) {
                Some(BraceKind::NamespaceBody) => blank_lines.inside_namespace as u32,
                Some(BraceKind::TypeBody | BraceKind::EnumBody) => blank_lines.inside_type as u32,
                _ => 0,
            };
            if inside > 0 {
                return (inside, max.max(inside));
            }
        }

        // `CSharpFormattingStage.VisitUsingList`: consecutive `using` directives are
        // written with exactly one line break, or `blank_lines_between_using_groups + 1`
        // when they fall into different groups.
        if token.ast.using_start {
            if let Some(prev_code) = self.prev_code(i) {
                if self.tokens[prev_code].text(self.src) == ";"
                    && self.tokens[prev_code].ast.using_directive
                {
                    let blank = self.using_group_blanks(prev_code, i);
                    return (blank, blank);
                }
            }
        }
        // `blank_lines_after_file_scoped_namespace_directive` is exact.
        if prev.text(self.src) == ";" && prev.ast.decl_end == DeclKind::Namespace {
            let after = blank_lines.after_file_scoped_namespace_directive as u32;
            return (after, after);
        }

        // No blank line is inserted directly next to a block brace.
        if pt == "{" || ct == "}" {
            return (0, max);
        }
        (self.blank_min_blanks(i), max)
    }

    /// Blank lines ReSharper puts between two `using` directives: none inside a group,
    /// `blank_lines_between_using_groups` otherwise.
    fn using_group_blanks(&self, prev_end: usize, next_start: usize) -> u32 {
        let groups = self.options.blank_lines.between_using_groups as u32;
        match (self.using_key(prev_end), self.using_key(next_start)) {
            (Some(left), Some(right)) => {
                // Aliases group with each other; symbol directives group when their
                // `static` flag matches and they share the first namespace segment.
                let same_group = if left.0 && right.0 {
                    true
                } else if !left.0 && !right.0 {
                    left.1 == right.1 && left.2 == right.2
                } else {
                    false
                };
                if same_group { 0 } else { groups }
            }
            _ => 0,
        }
    }

    /// `(is_alias, is_static, first segment of the imported name)` for the `using`
    /// directive that contains token `pos`.
    fn using_key(&self, pos: usize) -> Option<(bool, bool, String)> {
        let mut start = pos;
        loop {
            if self.tokens[start].ast.using_start {
                break;
            }
            if start == 0 {
                return None;
            }
            start -= 1;
        }
        let mut end = start;
        while end + 1 < self.tokens.len() {
            end += 1;
            if self.tokens[end].text(self.src) == ";" {
                break;
            }
        }
        let mut alias = false;
        let mut is_static = false;
        let mut first = String::new();
        let mut seen_name = false;
        for k in start + 1..=end {
            let token = &self.tokens[k];
            if token.kind.is_comment() {
                continue;
            }
            let text = token.text(self.src);
            match text {
                "using" | "global" => {}
                "static" => is_static = true,
                "=" => alias = true,
                ";" => break,
                _ => {
                    if !seen_name {
                        seen_name = true;
                        first.push_str(text);
                    }
                }
            }
        }
        Some((alias, is_static, first))
    }

    /// Minimum number of blank lines ReSharper inserts before token `i`.
    ///
    /// Mirrors the `BlankLinesAroundNodeRule` registrations in
    /// `CSharpFormatterInfoProviderBase.BlankLines()`: every member kind, statement kind and
    /// switch section carries a `blank_lines_*` option that forces blank lines around it.
    fn blank_min_blanks(&self, i: usize) -> u32 {
        let token = &self.tokens[i];
        // A comment behind a statement or member belongs to its line.
        let trailing = i >= 2
            && !token.kind.is_comment()
            && self.tokens[i - 1].kind.is_comment()
            && self.tokens[i - 1].gap.newlines == 0
            && !self.tokens[i - 2].is_trivia()
            && !matches!(self.tokens[i - 2].text(self.src), "{" | "," | "(");
        let last = if trailing { i - 2 } else { i - 1 };
        let prev = &self.tokens[last];
        let ct = token.text(self.src);
        let blank_lines = &self.options.blank_lines;
        let mut min = 0u32;

        // Members and other declaration units: `blank_lines_around_*`. A member whose
        // leading comment sits on its own line counts as multi-line, and the blank line
        // goes above the comment (see the comment branch below).
        if token.ast.decl_start != DeclKind::None
            && !prev.kind.is_comment()
            && prev.kind != TokenKind::Directive
        {
            // A member whose attributes move onto their own line is multi-line even when
            // the source kept it on one line.
            let multiline = self.member_multiline(i)
                || self.comment_attached_below(i)
                || token.ast.decl_start == DeclKind::Type
                || (ct == "["
                    && token.ast.member_attribute
                    && (token.ast.attribute == AttributePlacement::OwnLine
                        || self.attribute_list_long(i)));
            min = min.max(self.around_decl_min(token.ast.decl_start, multiline));
        }
        if token.kind.is_comment() && prev.kind != TokenKind::Directive {
            if let Some(next) = self.next_code(i) {
                let decl = &self.tokens[next];
                // A blank line below the comment detaches it from the declaration.
                let detached = self.tokens[i + 1..=next]
                    .iter()
                    .any(|token| token.gap.newlines > 1);
                if decl.ast.decl_start != DeclKind::None
                    && !detached
                    && self.declaration_comment_start(next) == Some(i)
                {
                    min = min.max(self.around_decl_min(decl.ast.decl_start, true));
                }
            }
        }
        if prev.ast.decl_end != DeclKind::None && token.kind != TokenKind::Directive {
            let multiline = self.decl_end_multiline(last)
                || trailing && self.trailing_comment_spans_lines(last);
            min = min.max(self.around_decl_min(prev.ast.decl_end, multiline));
        }

        // Statements that own a block, span several lines, or transfer control.
        // A bare block statement is not a "block statement" for ReSharper: it gets no
        // separating blank lines of its own.
        let leading_comment =
            token.ast.stmt_start != StmtKind::None && self.statement_comment_start(i).is_some();
        if !leading_comment {
            min = min.max(self.statement_before_blanks(i));
        }
        if token.kind.is_comment()
            && prev.kind != TokenKind::Directive
            && prev.ast.colon != ColonKind::SwitchLabel
            && let Some(next) = self.next_code(i)
            && self.statement_comment_start(next) == Some(i)
        {
            min = min.max(self.statement_before_blanks(next));
        }
        // A comment that closes a block (nothing but `}` follows) is not the start of a
        // statement, so the separation rules for statements do not apply to it.
        let trailing_comment = token.kind.is_comment()
            && self
                .next_code(i)
                .is_some_and(|next| matches!(self.tokens[next].text(self.src), "}"));
        if prev.ast.stmt_end != StmtKind::None
            && prev.ast.stmt_end != StmtKind::Block
            && !trailing_comment
        {
            let kind = prev.ast.stmt_end;
            if kind == StmtKind::Switch || prev.ast.stmt_end_has_block {
                min = min.max(blank_lines.after_block_statements as u32);
            }
            if prev.ast.stmt_end_multiline || prev.ast.stmt_end_has_block {
                min = min.max(blank_lines.after_multiline_statements as u32);
            }
            if prev.ast.stmt_end_control != 0 && self.separate_after(i) {
                min = min.max(blank_lines.after_control_transfer_statements as u32);
            }
        }

        // Switch sections: blank lines before/after the labels and around whole sections.
        if matches!(ct, "case" | "default") && token.ast.switch_section {
            min = min.max(blank_lines.before_case as u32);
            if !token.ast.switch_section_inline {
                min = min.max(blank_lines.around_multiline_case_section as u32);
            }
            if token.ast.switch_section_block_first {
                min = min.max(blank_lines.around_block_case_section as u32);
            }
        }
        if prev.ast.switch_section && !token.ast.switch_section {
            if !prev.ast.switch_section_inline {
                min = min.max(blank_lines.around_multiline_case_section as u32);
            }
            if prev.ast.switch_section_block_last {
                min = min.max(blank_lines.around_block_case_section as u32);
            }
        }
        if prev.ast.colon == ColonKind::SwitchLabel
            && !self
                .next_code(i)
                .is_some_and(|next| matches!(self.tokens[next].text(self.src), "case" | "default"))
        {
            min = min.max(blank_lines.after_case as u32);
        }

        // Blank lines the author left above a single-line comment.
        if token.kind == TokenKind::LineComment
            && !self.tokens[i].text(self.src).starts_with("////")
        {
            min = min.max(blank_lines.before_single_line_comment as u32);
        }

        // The first code token after the file's leading comment block.
        if prev.kind.is_comment() && !token.kind.is_comment() && self.leading_comment_run(i - 1) {
            min = min.max(blank_lines.after_start_comment as u32);
        }

        // The first non-using token after the last `using` of a using list.
        if prev.ast.using_end && token.kind != TokenKind::Directive {
            min = min.max(blank_lines.after_using_list as u32);
        }

        min
    }

    fn statement_before_blanks(&self, i: usize) -> u32 {
        let token = &self.tokens[i];
        let kind = token.ast.stmt_start;
        if matches!(kind, StmtKind::None | StmtKind::Block)
            || token.ast.stmt_parent != StmtKind::None
        {
            return 0;
        }
        // Nothing is inserted between a `case` label or a directive and the statement.
        let prev = &self.tokens[i - 1];
        if prev.kind == TokenKind::Directive || prev.ast.colon == ColonKind::SwitchLabel {
            return 0;
        }
        let blank_lines = &self.options.blank_lines;
        let mut min = 0;
        if kind == StmtKind::Switch || token.ast.stmt_start_has_block {
            min = min.max(blank_lines.before_block_statements as u32);
        }
        if token.ast.stmt_start_multiline || token.ast.stmt_start_has_block {
            min = min.max(blank_lines.before_multiline_statements as u32);
        }
        if token.ast.stmt_start_control != 0 && self.separate_before(i) {
            min = min.max(blank_lines.before_control_transfer_statements as u32);
        }
        min
    }

    fn statement_comment_start(&self, i: usize) -> Option<usize> {
        if self.tokens[i].ast.stmt_start == StmtKind::None || self.tokens[i].gap.newlines != 1 {
            return None;
        }
        let start = self.declaration_comment_start(i)?;
        (start..i)
            .all(|j| j == start || self.tokens[j].gap.newlines == 1)
            .then_some(start)
    }

    /// Blank lines forced by `blank_lines_around_*` for a declaration of `kind`.
    fn around_decl_min(&self, kind: DeclKind, multiline: bool) -> u32 {
        let blank_lines = &self.options.blank_lines;
        let value = match kind {
            DeclKind::None => return 0,
            DeclKind::Namespace => blank_lines.around_namespace,
            DeclKind::Type => {
                if multiline {
                    blank_lines.around_type
                } else {
                    blank_lines.around_single_line_type
                }
            }
            DeclKind::Field => {
                if multiline {
                    blank_lines.around_field
                } else {
                    blank_lines.around_single_line_field
                }
            }
            DeclKind::Property => {
                if multiline {
                    blank_lines.around_property
                } else {
                    blank_lines.around_single_line_property
                }
            }
            DeclKind::AutoProperty => {
                if multiline {
                    blank_lines.around_auto_property
                } else {
                    blank_lines.around_single_line_auto_property
                }
            }
            DeclKind::Accessor => {
                if multiline {
                    blank_lines.around_accessor
                } else {
                    blank_lines.around_single_line_accessor
                }
            }
            DeclKind::Invocable => {
                if multiline {
                    blank_lines.around_invocable
                } else {
                    blank_lines.around_single_line_invocable
                }
            }
            DeclKind::LocalMethod => {
                if multiline {
                    blank_lines.around_local_method
                } else {
                    blank_lines.around_single_line_local_method
                }
            }
        };
        value as u32
    }

    /// Whether the declaration ending at token `j` spans several lines after formatting.
    fn decl_end_multiline(&self, j: usize) -> bool {
        let token = &self.tokens[j];
        let start = self
            .tokens
            .partition_point(|other| other.start < token.ast.decl_end_start);
        // A documented member is separated from the next one even when it is one line long.
        let documented = start > 0 && self.tokens[start - 1].text(self.src).starts_with("///");
        if documented || self.declaration_spans_lines(start) {
            return true;
        }
        token.text(self.src) == "}" && !self.layout.inline_close(j)
    }

    /// Whether a comment on the line of the member that ends at `end` spans several lines.
    fn trailing_comment_spans_lines(&self, end: usize) -> bool {
        self.tokens.get(end + 1).is_some_and(|token| {
            token.kind == TokenKind::BlockComment
                && token.gap.newlines == 0
                && token.text(self.src).contains('\n')
        })
    }

    /// Whether comment lines follow the member starting at `i` with no blank line around
    /// them. `ReSharper` counts such a member as multi-line. Documentation comments belong
    /// to the next member only.
    fn comment_attached_below(&self, i: usize) -> bool {
        let start = self.tokens[i].start;
        let Some(end) = (i..self.tokens.len()).find(|&j| {
            let ast = &self.tokens[j].ast;
            ast.decl_end != DeclKind::None && ast.decl_end_start == start
        }) else {
            return false;
        };
        if self.trailing_comment_spans_lines(end) {
            return true;
        }
        let mut below = self.tokens[end + 1..]
            .iter()
            .skip_while(|token| token.kind.is_comment() && token.gap.newlines == 0);
        let attached = below.next().is_some_and(|token| {
            token.kind.is_comment()
                && token.gap.newlines == 1
                && !is_doc_comment(token.text(self.src))
        });
        attached
            && below
                .find(|token| !token.kind.is_comment() || token.gap.newlines > 1)
                .is_some_and(|token| token.gap.newlines <= 1)
    }

    /// The first token of the comment run that leads the declaration starting at `i`, when
    /// that comment starts its own line.
    fn declaration_comment_start(&self, i: usize) -> Option<usize> {
        if i == 0 || !self.tokens[i - 1].kind.is_comment() {
            return None;
        }
        let mut start = i - 1;
        while start > 0
            && self.tokens[start - 1].kind.is_comment()
            && (start - 1 == 0 || self.tokens[start - 1].gap.newlines > 0)
            && self.tokens[start].gap.newlines > 0
        {
            start -= 1;
        }
        if start == 0 || self.tokens[start].gap.newlines > 0 {
            Some(start)
        } else {
            None
        }
    }

    /// Whether token `i-1` closes the file's leading comment block.
    fn leading_comment_run(&self, j: usize) -> bool {
        self.tokens[..=j]
            .iter()
            .all(|token| token.kind.is_comment())
    }

    /// `AdditionalCheckForBlankLineBefore` of `BlankLinesAroundControlTransferStatement`.
    fn separate_before(&self, i: usize) -> bool {
        let current = (
            self.tokens[i].ast.stmt_start_control,
            self.tokens[i].ast.stmt_start_control_level,
        );
        let prev = &self.tokens[i - 1];
        if prev.ast.stmt_end == StmtKind::None {
            return current.0 != 0;
        }
        let previous = (prev.ast.stmt_end_control, prev.ast.stmt_end_control_level);
        should_separate(current, previous)
    }

    /// `AdditionalCheckForBlankLineAfter` of `BlankLinesAroundControlTransferStatement`.
    fn separate_after(&self, i: usize) -> bool {
        let prev = &self.tokens[i - 1];
        let current = (prev.ast.stmt_end_control, prev.ast.stmt_end_control_level);
        let token = &self.tokens[i];
        if token.ast.stmt_start == StmtKind::None {
            return current.0 != 0;
        }
        let next = (
            token.ast.stmt_start_control,
            token.ast.stmt_start_control_level,
        );
        should_separate(current, next)
    }

    fn base_newlines_before(&self, i: usize) -> u32 {
        let token = &self.tokens[i];
        let prev = &self.tokens[i - 1];
        let pt = prev.text(self.src);
        let ct = token.text(self.src);
        let gap = token.gap.newlines;
        let in_inline = self.layout.inside_inline[i];
        let cap = self.blank_cap_at(i);

        if self.options.wrap.before_binary_opsign
            && gap > 0
            && self.layout.expressions.binary_operator[i - 1]
            && (prev.gap.newlines > 0 || self.joins_operand(i))
            && !token.is_trivia()
            && token.kind != TokenKind::Directive
        {
            return 0;
        }

        // Constructs re-flowed by `keep_existing_*_arrangement = false` lose their breaks.
        if self.layout.collapsed[i] {
            return 0;
        }
        // The head of a lone lambda argument stays next to the `(`.
        if pt == "(" && gap > 0 && !token.is_trivia() && self.holds_single_lambda(i - 1) {
            return 0;
        }
        // A collection expression that spans lines is laid out like a block.
        if !in_inline && !token.is_trivia() && !prev.is_trivia() {
            let collection = |open: usize| {
                self.tokens[open].ast.bracket == BracketKind::CollectionExpression
                    && self.collection_multiline(open)
            };
            if ct == "[" && !matches!(pt, "(" | "[" | "{" | "," | ".." | "?[") && collection(i) {
                return 1;
            }
            if pt == "[" && ct != "]" && collection(i - 1) {
                return 1;
            }
            if ct == "]" {
                let open = self.layout.match_close[i];
                if open != usize::MAX && open + 1 != i && collection(open) {
                    return 1;
                }
            }
        }
        // A parenthesis whose arrangement is not kept hugs its neighbours: no break right
        // after the `(` and none right before the `)`.
        if self.layout.paren_tight[i] {
            return 0;
        }

        // Region directives: `around_region` is the blank line before `#region`,
        // `inside_region` the padding just after `#region` and before `#endregion`.
        if directive_name(ct) == "region" && pt != "{" {
            return (self.options.blank_lines.around_region as u32 + 1).min(cap);
        }
        if directive_name(ct) == "endregion" {
            return (self.options.blank_lines.inside_region as u32 + 1).min(cap);
        }
        if prev.kind == TokenKind::Directive && directive_name(pt) == "region" {
            return (self.options.blank_lines.inside_region as u32 + 1).min(cap);
        }

        // Directives always own a line, but keep a blank line the author left before them.
        if token.kind == TokenKind::Directive {
            return gap.max(1).min(cap);
        }
        if prev.kind == TokenKind::Directive {
            return gap.max(1).min(cap);
        }
        if prev.kind == TokenKind::LineComment {
            return gap.max(1).min(cap);
        }
        if token.ast.in_query && self.let_breaks.contains_key(&i) {
            return gap.max(1).min(cap);
        }
        let chopped = match token.ast.query_token {
            QueryToken::Clause(start) => self.queries.get(&start).is_some_and(|q| q.chop),
            QueryToken::Into(start) => {
                self.options.place.linq_into_on_new_line
                    && self.queries.get(&start).is_some_and(|q| q.chop)
            }
            _ => false,
        };
        if chopped {
            return gap.max(1).min(cap);
        }
        if self.reflow_query_gap(i) {
            return 0;
        }
        if token.kind == TokenKind::LineComment && gap > 0 {
            return gap.min(cap);
        }

        // A chopped conditional breaks on one side of its operators and never on the other.
        let expressions = &self.layout.expressions;
        let break_token = if self.options.wrap.before_ternary_opsigns {
            i
        } else {
            i - 1
        };
        if expressions.chopped_ternary[break_token] && !in_inline && !token.is_trivia() {
            return 1;
        }
        if expressions.trailing_colon[i - 1] && !in_inline {
            return 1;
        }
        if expressions.misplaced_break[i] {
            return 0;
        }
        // A comma stays with the element it ends.
        if ct == "," && gap > 0 && !prev.is_trivia() && !self.options.wrap.before_comma {
            return 0;
        }

        // Trailing line comments stay on the line they were written on, unless they follow
        // an opening brace and `allow_comment_after_lbrace` is off.
        if token.kind == TokenKind::LineComment
            && gap == 0
            && !(pt == "{" && !in_inline && !self.options.place.allow_comment_after_lbrace)
        {
            return 0;
        }

        // Keep a block comment on the line it was written on.
        if token.kind == TokenKind::BlockComment && gap == 0 && !(pt == "{" && !in_inline) {
            return 0;
        }

        // One-line accessor lists drop the author's breaks behind comments, too.
        if in_inline
            && prev.kind == TokenKind::BlockComment
            && self.layout.enclosing_open[i] != usize::MAX
            && self.tokens[self.layout.enclosing_open[i]].ast.brace == BraceKind::AccessorList
        {
            return 0;
        }
        // A comment behind an accessor, an enum member or a statement ends the line; one at
        // the start of an initializer, pattern or switch expression does not.
        if prev.kind == TokenKind::BlockComment && gap == 0 && !in_inline && i >= 2 {
            let open = self.layout.enclosing_open[i];
            let braces = if open == usize::MAX {
                BraceKind::None
            } else {
                self.tokens[open].ast.brace
            };
            let before = self.tokens[i - 2].text(self.src);
            let ends_line = match braces {
                BraceKind::AccessorList => matches!(before, ";" | "}"),
                BraceKind::EnumBody => before == ",",
                _ => {
                    token.ast.stmt_start != StmtKind::None
                        && self.tokens[i - 2].ast.stmt_end != StmtKind::None
                }
            };
            if ends_line && !token.is_trivia() && ct != "}" {
                return 1;
            }
            if before == "{"
                && matches!(
                    braces,
                    BraceKind::Initializer | BraceKind::Pattern | BraceKind::SwitchExpression
                )
                && ct != "}"
            {
                return 0;
            }
        }
        // A block comment that starts a line keeps the following code on a new line.
        if prev.kind == TokenKind::BlockComment && gap == 0 && prev.gap.newlines > 0 {
            return 1;
        }

        // `place_record_field_attribute_on_same_line = never` puts the attributes of a
        // record primary-constructor parameter on their own line, which also expands the
        // parameter list.
        if self.options.place.record_field_attribute_on_same_line == SameLinePlacement::Never
            && self.record_parameter_attribute(if ct == "[" { i } else { i - 1 })
            && (ct == "[" || pt == "]")
        {
            return gap.max(1).min(cap);
        }

        // A section that spans lines gives every section and the parameter a line of its own;
        // short ones stay in front of the parameter.
        if pt == "]"
            && !token.is_trivia()
            && let Some(expanded) = self.parameter_sections(i - 1)
        {
            if expanded {
                return 1;
            }
            if ct != "[" && !self.attribute_list_long(self.attribute_run_start(i - 1)) {
                return 0;
            }
        }

        // A long attribute list moves the parameter it belongs to below it.
        if pt == "]"
            && prev.ast.bracket == BracketKind::Attribute
            && ct != "["
            && self.parameter_attribute(i - 1)
            && self.attribute_list_long(self.attribute_run_start(i - 1))
        {
            return 1;
        }

        // The parameters of a lambda written over several lines sit between its parentheses.
        if gap == 0 && !token.is_trivia() {
            let open = if pt == "(" {
                i - 1
            } else {
                self.layout.match_close[i]
            };
            if (pt == "(" && ct != ")" && self.options.wrap.after_declaration_lpar
                || ct == ")" && pt != "(" && self.options.wrap.before_declaration_rpar)
                && open != usize::MAX
                && self.tokens[open].ast.lambda_parameter_list
                && self.layout.match_close[open] != usize::MAX
                && (open + 1..=self.layout.match_close[open])
                    .any(|j| self.tokens[j].gap.newlines > 0)
            {
                return 1;
            }
        }

        // Attribute sections follow ReSharper's per-member placement: fields, properties,
        // events and indexers keep them on the declaration line, while types, methods,
        // local functions and the rest put them on their own line. An XML doc comment
        // above the member always forces the attribute onto its own line.
        if pt == "]" && prev.ast.member_attribute {
            // The whole run of sections shares one placement; judge it from its last `]`.
            let placement = self.attribute_placement(self.attribute_run_end(i - 1));
            let keep_arrangement = self.options.keep.attribute_arrangement;
            if ct == "[" {
                // Consecutive attribute sections stay together while they belong on the
                // declaration line; a run that owns its line gets one section per line
                // unless `keep_existing_attribute_arrangement` preserves the layout.
                if !keep_arrangement {
                    // The sections of a field share a line even when the field moves down.
                    let field = token.ast.attribute == AttributePlacement::SameLine;
                    if field
                        && placement != AttributePlacement::SameLineIfSingleLine
                        && !self.attribute_run_multiline(
                            self.attribute_run_start(i - 1),
                            self.attribute_run_end(i - 1),
                        )
                    {
                        return 0;
                    }
                    match placement {
                        AttributePlacement::OwnLine => return 1,
                        AttributePlacement::SameLine => return 0,
                        _ => {}
                    }
                }
            } else {
                match placement {
                    // A run kept on the declaration line is pulled back up unless the
                    // author's arrangement is being preserved.
                    AttributePlacement::SameLine if !keep_arrangement => return 0,
                    AttributePlacement::OwnLine => return 1,
                    AttributePlacement::SameLine
                    | AttributePlacement::SameLineIfSingleLine
                    | AttributePlacement::None => {}
                }
            }
        }
        // `keep_existing_embedded_arrangement = false` also puts every statement of a switch
        // section on a line of its own.
        if !self.options.keep.embedded_arrangement
            && !in_inline
            && token.ast.switch_section
            && token.ast.stmt_start != StmtKind::None
            && token.ast.stmt_parent == StmtKind::None
            && !token.is_trivia()
            && !matches!(ct, "{" | "}")
            && (pt == ";" || (pt == ":" && prev.ast.colon == ColonKind::SwitchLabel))
        {
            return gap.max(1).min(cap);
        }
        // Switch sections written on one line stay on one line (stacked labels still break).
        if prev.ast.switch_section
            && prev.ast.switch_section_inline
            && !self.is_case_label(i)
            && !matches!(ct, "}")
        {
            return 0;
        }
        // `break;` keeps the author's line: appended after the previous statement when it was
        // written that way, on its own line otherwise.
        if pt == ";" && ct == "break" && prev.ast.switch_section {
            return gap.min(cap);
        }

        // `special_else_if_treatment = false` makes `else` own an embedded `if` statement.
        if pt == "else" && ct == "if" && !self.options.special_else_if_treatment {
            return gap.max(1).min(cap);
        }
        if pt == "}" && matches!(ct, "else" | "catch" | "finally") {
            let force = match ct {
                "else" => self.options.newline.before_else,
                "catch" => self.options.newline.before_catch,
                _ => self.options.newline.before_finally,
            };
            // A blank line the author left between the brace and the keyword is preserved.
            return gap.max(u32::from(force)).min(cap);
        }
        if pt == "}" && ct == "while" {
            if self.while_ends_do_while(i) {
                return 0;
            }
            // A `while` statement after a block keeps the author's separation.
            return gap.max(1).min(cap);
        }

        // Member separation: ReSharper's defaults insert one blank line around any
        // member that spans multiple lines, and around type declarations even when
        // they are one-liners. One-line members of the same kind stay grouped.
        if self.is_member_start(i)
            && matches!(pt, "}" | ";")
            && !matches!(ct, "}" | ";" | ")" | ",")
        {
            // The default separation comes from the `blank_lines_around_*` rules applied
            // by `blank_min_blanks`; `blank_lines_between_members` overrides it.
            let blank = self
                .options
                .blank_lines
                .between_members
                .map_or(0, |b| b as u32);
            if blank > 0 {
                return gap.max(blank + 1).min(cap);
            }
            return gap.max(1).min(cap);
        }

        // A multi-line statement terminated by `;` (do-while) or a local function
        // declaration is followed by a blank line.
        if pt == ";"
            && (prev.ast.do_statement || self.ends_local_function(i - 1))
            && !matches!(ct, "}")
        {
            return gap.max(2).min(cap);
        }

        if ct == "{" {
            if self.layout.brace_inline[i] {
                // A single-line body stays inline, but ReSharper keeps the author's break
                // before a pattern brace (`x is` on one line, `{ } y` on the next).
                if token.ast.brace == BraceKind::Pattern {
                    return gap.min(cap);
                }
                if token.ast.brace == BraceKind::Initializer && !in_inline {
                    if pt == "{" {
                        return gap.max(1).min(cap);
                    }
                    if self.layout.moved_brace[i] {
                        return 1;
                    }
                    return gap.min(1);
                }
                return 0;
            }
            if prev.kind == TokenKind::LineComment {
                return 1;
            }
            let category = brace_category(&self.layout, self.tokens, i);
            let force = u32::from(self.options.newline.before_open_brace.contains(category));
            if force > 0 {
                // A blank line the author left before the brace is preserved.
                return gap.max(force).min(cap);
            }
            return 0;
        }

        // Blanks just inside a brace are dropped by `blank_cap_at` (unless
        // `remove_blank_lines_near_braces_*` is off), so the author's gap is kept up to
        // the cap here.
        if ct == "}" {
            if in_inline {
                return 0;
            }
            if pt == "{" {
                return gap.max(1).min(cap);
            }
            return gap.max(1).min(cap);
        }

        if pt == "{" {
            if in_inline {
                return 0;
            }
            return gap.max(1).min(cap);
        }

        if pt == ";" {
            if in_inline {
                return 0;
            }
            if prev.ast.semicolon == SemicolonKind::ForStatement {
                // A `for` header broken over several lines keeps its layout.
                return gap.min(1);
            }
            return gap.max(1).min(cap);
        }

        if self.is_case_label(i) {
            return if in_inline { 0 } else { gap.max(1).min(cap) };
        }

        if pt == ":" && matches!(prev.ast.colon, ColonKind::SwitchLabel | ColonKind::Label) {
            if in_inline {
                return 0;
            }
            // `case` labels keep the author's inline statements; goto labels own a line,
            // except when they are followed by an empty statement.
            if prev.ast.colon == ColonKind::Label && ct != ";" {
                return gap.max(1).min(cap);
            }
            return gap.min(cap);
        }

        if pt == "," && !in_inline {
            if prev.ast.comma == CommaKind::EnumBody {
                // Enum members always get their own line, but blank lines are preserved.
                return gap.max(1).min(cap);
            }
            if prev.ast.comma == CommaKind::SwitchExpression {
                // Switch-expression arms keep the author's line breaks unless the
                // arrangement is not kept, in which case every arm starts a line.
                if !self.options.keep.switch_expression_arrangement {
                    return gap.max(1).min(cap);
                }
                return gap.min(1);
            }
        }

        if pt == "}" {
            // Accessor bodies are kept inline, but each accessor starts on its own line.
            if prev.ast.brace == BraceKind::Block && prev.ast.brace_owner == BraceOwner::Accessor {
                return gap.max(1).min(cap);
            }
            // A broken argument/parameter list keeps its closing delimiter on its own line.
            if matches!(ct, ")" | "]") && gap > 0 {
                return gap.min(cap);
            }
            if self.layout.inline_close(i - 1) && gap == 0 {
                return 0;
            }
            if ct == ";" && prev.ast.brace == BraceKind::Block {
                // An empty statement after a block keeps its own line (`}` then `;`).
                return gap.min(cap);
            }
            if matches!(ct, ";" | "," | ")" | "]" | "!" | "=") {
                return 0;
            }
            // What goes on with the expression keeps the author's break, but no blank line.
            if matches!(ct, "." | "?." | "with") || self.layout.expressions.binary_operator[i] {
                return gap.min(1);
            }
            if token.kind.is_comment() {
                // A comment attaches to the code around it; keep the author's gap.
                return gap.max(1).min(cap);
            }
            if matches!(ct, "}" | ";") {
                return gap.max(1).min(cap);
            }
            // Braces that do not close a statement (object/collection initializers,
            // anonymous types, switch expressions, property patterns) keep the source gap.
            if matches!(
                prev.ast.brace_owner,
                BraceOwner::Initializer
                    | BraceOwner::AnonymousType
                    | BraceOwner::SwitchExpression
                    | BraceOwner::Pattern
                    | BraceOwner::None
            ) {
                return gap.min(cap);
            }
            // Separating blank lines are supplied by `blank_min_blanks`; keep the
            // author's gap otherwise.
            return gap.max(1).min(cap);
        }

        if let Some(blank) = self.options.blank_lines.between_members {
            if self.is_member_start(i) && matches!(pt, "}" | ";") && !matches!(ct, "}" | ";") {
                return (blank as u32 + 1).min(cap);
            }
        }

        if directive_name(pt) == "region" {
            return (self.options.blank_lines.inside_region as u32 + 1).min(cap);
        }

        // `keep_existing_embedded_arrangement = false` positions the body of an `if`,
        // `else`, `for`, `foreach`, `while`, `using`, `lock` or `fixed` statement according
        // to `place_simple_embedded_statement_on_same_line`.
        if !self.options.keep.embedded_arrangement
            && !in_inline
            && let Some(same_line) = self.embedded_statement_same_line(i)
        {
            return if same_line { 0 } else { gap.max(1).min(cap) };
        }

        // `keep_existing_expr_member_arrangement = false` pulls the arrow of an expression
        // body back onto the declaration line.
        if ct == "=>"
            && token.ast.has(flags::EXPRESSION_BODIED)
            && !self.options.keep.expr_member_arrangement
            && !in_inline
            && !prev.kind.is_comment()
        {
            return 0;
        }

        gap.min(cap)
    }

    fn while_ends_do_while(&self, i: usize) -> bool {
        let mut depth = 0i32;
        for j in i..self.tokens.len() {
            match self.tokens[j].text(self.src) {
                "(" => depth += 1,
                ")" => {
                    depth -= 1;
                    if depth == 0 {
                        return self
                            .next_code(j)
                            .is_some_and(|next| self.tokens[next].text(self.src) == ";");
                    }
                }
                _ => {}
            }
        }
        false
    }

    fn is_member_start(&self, i: usize) -> bool {
        self.tokens[i].ast.member_start
    }

    /// Whether token `i` starts the non-block body of a single-statement owner
    /// (`if`/`else`/`for`/`foreach`/`while`/`using`/`lock`/`fixed`), and whether it should
    /// stay on the owner's line under
    /// `place_simple_embedded_statement_on_same_line`.
    fn embedded_statement_same_line(&self, i: usize) -> Option<bool> {
        let token = &self.tokens[i];
        let ct = token.text(self.src);
        if token.kind.is_comment() || matches!(ct, "{" | "}" | ";") {
            return None;
        }
        // `else if` is a compound statement, not an embedded body.
        if ct == "if"
            && self
                .prev_code(i)
                .is_some_and(|prev| self.tokens[prev].text(self.src) == "else")
        {
            return None;
        }
        if token.ast.stmt_parent == StmtKind::None {
            return None;
        }
        Some(
            match self.options.place.simple_embedded_statement_on_same_line {
                SameLinePlacement::Always => true,
                SameLinePlacement::Never => false,
                SameLinePlacement::IfOwnerIsSingleLine => !self.owner_multiline_except_body(i),
            },
        )
    }

    /// Whether the statement that owns the embedded body starting at `i` spans several
    /// lines, ignoring the body itself (the body's own breaks do not count).
    fn owner_multiline_except_body(&self, i: usize) -> bool {
        let token = &self.tokens[i];
        let start = token.ast.stmt_parent_start;
        let end = token.ast.stmt_parent_end;
        let body = token.ast.stmt_start_end;
        let head_end = if i > 0 {
            self.tokens[i - 1].end
        } else {
            token.start
        };
        if end <= start || body < token.start {
            return true;
        }
        let head = self.src.get(start..head_end).unwrap_or("");
        let tail = self.src.get(body..end).unwrap_or("");
        head.contains('\n') || tail.contains('\n')
    }

    /// Whether the attribute section closed by the `]` at `i` belongs to a parameter of a
    /// declaration.
    fn parameter_attribute(&self, i: usize) -> bool {
        let start = self.attribute_run_start(i);
        let open = self.layout.enclosing_open[start];
        // Only a chopped list gives the parameter a line of its own.
        open != usize::MAX
            && self.tokens[start].gap.newlines > 0
            && !self.tokens[open].ast.lambda_parameter_list
            && matches!(
                self.tokens[open].ast.paren,
                ParenKind::ParameterList | ParenKind::PrimaryConstructorParameterList
            )
    }

    /// Whether token `i` (the `[` or `]` of an attribute section) sits in the parameter
    /// list of a record primary constructor.
    fn record_parameter_attribute(&self, i: usize) -> bool {
        // For the closing `]` the innermost delimiter is the section itself.
        let index = if self.tokens[i].text(self.src) == "]" {
            let open = self.layout.match_close[i];
            if open == usize::MAX {
                return false;
            }
            open
        } else {
            i
        };
        if self.tokens[index].ast.bracket != BracketKind::Attribute {
            return false;
        }
        let open = self.layout.enclosing_open[index];
        if open == usize::MAX
            || !matches!(
                self.tokens[open].ast.paren,
                ParenKind::ParameterList | ParenKind::PrimaryConstructorParameterList
            )
        {
            return false;
        }
        let mut j = open;
        while j > 0 {
            j -= 1;
            match self.tokens[j].text(self.src) {
                "record" => return true,
                "{" | "}" | ";" => return false,
                _ => {}
            }
        }
        false
    }

    /// Whether the declaration whose attribute section ends just before `i` is preceded by
    /// an XML doc comment (`///`), which forces its attributes onto their own line.
    fn member_has_doc_comment(&self, i: usize) -> bool {
        let mut k = i;
        while k > 0 && !self.tokens[k].ast.member_start {
            k -= 1;
        }
        if k == 0 {
            return false;
        }
        let prev = &self.tokens[k - 1];
        prev.kind == TokenKind::LineComment && prev.text(self.src).trim_start().starts_with("///")
    }

    /// Whether token `i` is the last token of a local function declaration. The
    /// `local_function` flag is set on every token inside the declaration, so this requires
    /// the token to close the body or terminate an expression-bodied declaration.
    fn ends_local_function(&self, i: usize) -> bool {
        let token = &self.tokens[i];
        if !token.ast.local_function {
            return false;
        }
        match token.text(self.src) {
            "}" => token.ast.brace_owner == BraceOwner::LocalFunction,
            ";" => {
                // An expression-bodied local function only gets a separating blank line
                // when its declaration spans several lines (for example, an attribute on
                // its own line).
                let multiline = self.local_function_start(i).is_some_and(|start| {
                    self.declaration_multiline(start)
                        || (self.tokens[start].ast.member_attribute
                            && self.tokens[start].ast.attribute == AttributePlacement::OwnLine)
                });
                multiline
                    && self
                        .tokens
                        .get(i + 1)
                        .is_none_or(|next| !next.ast.local_function)
            }
            _ => false,
        }
    }

    /// Index of the first token of the local function declaration that contains token `i`.
    fn local_function_start(&self, i: usize) -> Option<usize> {
        let mut j = i;
        loop {
            if self.tokens[j].ast.member_start {
                return Some(j);
            }
            if j == 0 {
                return None;
            }
            j -= 1;
        }
    }

    /// Whether the `;` at `i` ends a body-less accessor.
    fn closes_accessor(&self, i: usize) -> bool {
        let open = self.layout.enclosing_open[i];
        open != usize::MAX && self.tokens[open].ast.brace == BraceKind::AccessorList
    }

    /// Whether the expression-bodied or semicolon-terminated declaration starting at `i`
    /// spans several lines once its attributes are placed.
    fn declaration_spans_lines(&self, i: usize) -> bool {
        let mut depth = 0i32;
        for j in i..self.tokens.len() {
            let token = &self.tokens[j];
            let text = token.text(self.src);
            if token.kind == TokenKind::String
                && token.ast.has(flags::EXPRESSION_BODIED)
                && text.contains(['\r', '\n'])
            {
                return true;
            }
            if j > i && !token.is_trivia() {
                let after_attribute = self.tokens[j - 1].text(self.src) == "]"
                    && self.tokens[j - 1].ast.member_attribute;
                let breaks = if after_attribute {
                    self.base_newlines_before(j) > 0
                } else {
                    token.gap.newlines > 0 && !self.joins_operand(j) && !self.reflow_query_gap(j)
                };
                if breaks {
                    // Braces decide for themselves whether they open a line.
                    return text != "{" && text != "}";
                }
            }
            match text {
                "(" | "[" | "?[" => depth += 1,
                ")" | "]" => depth -= 1,
                ";" if depth <= 0
                    && token.ast.semicolon != SemicolonKind::None
                    && !self.closes_accessor(j) =>
                {
                    return false;
                }
                "}" if depth <= 0
                    && token.ast.brace == BraceKind::AccessorList
                    && self
                        .next_code(j)
                        .is_none_or(|next| self.tokens[next].text(self.src) != "=") =>
                {
                    return false;
                }
                "," if token.ast.comma == CommaKind::EnumBody => return false,
                "}" if token.ast.brace == BraceKind::EnumBody => return false,
                // An inline accessor list may be followed by an initializer.
                "{" if token.ast.brace == BraceKind::AccessorList
                    && self.layout.brace_inline[j] => {}
                "{" if token.ast.brace == BraceKind::AccessorList
                    || token.ast.brace == BraceKind::Block
                    || token.ast.brace == BraceKind::TypeBody =>
                {
                    return false;
                }
                _ => {}
            }
        }
        false
    }

    /// With user line breaks disabled, rejoin query clauses and their operands.
    /// A nested expression still owns its internal breaks.
    fn reflow_query_gap(&self, i: usize) -> bool {
        if self.options.keep.user_linebreaks || i == 0 || self.tokens[i - 1].is_trivia() {
            return false;
        }
        match self.tokens[i].ast.query_token {
            QueryToken::None => false,
            QueryToken::From { .. } => self.tokens[i - 1].text(self.src) == "(",
            _ => !self.tokens[i].is_trivia(),
        }
    }

    /// Whether the member (or local function) starting at `i` will span multiple lines.
    fn member_multiline(&self, i: usize) -> bool {
        let n = self.tokens.len();
        let mut j = i;
        if self.declaration_spans_lines(i) {
            return true;
        }
        while j < n {
            match self.tokens[j].text(self.src) {
                "{" => {
                    let close = self.layout.brace_match[j];
                    if close == usize::MAX || !self.layout.brace_inline[j] {
                        return true;
                    }
                    match self.tokens.get(close + 1).map(|t| t.text(self.src)) {
                        Some(";" | "}" | ",") => return false,
                        Some("=") => j = close + 1,
                        _ => return false,
                    }
                }
                "}" | ";" => return false,
                _ => j += 1,
            }
        }
        false
    }

    /// Whether a space separates token `i` from its predecessor on the same line.
    fn should_space(&self, i: usize) -> bool {
        space_between(self.src, self.tokens, self.layout, self.options, i)
    }
}

#[allow(clippy::too_many_arguments)]
fn rsharp_space(options: &FormatOptions, key: &str, default: bool) -> bool {
    options.space.resharper.get(key).copied().unwrap_or(default)
}

/// The granular `resharper_space_around_*_op` override for an operator, if set.
fn binary_operator_space(options: &FormatOptions, operator: &str) -> Option<bool> {
    let key = match operator {
        "+" | "-" => "around_additive_op",
        "*" | "/" | "%" => "around_multiplicative_op",
        "<<" | ">>" | ">>>" => "around_shift_op",
        "<" | ">" | "<=" | ">=" => "around_relational_op",
        "==" | "!=" => "around_equality_op",
        "&" | "|" | "^" => "around_bitwise_op",
        "&&" | "||" => "around_logical_op",
        "??" => "around_nullcoalescing_op",
        "=>" => "around_lambda_arrow",
        _ if is_assignment_operator(operator) => "around_assignment_op",
        _ => return None,
    };
    options.space.resharper.get(key).copied()
}

fn before_paren_space(options: &FormatOptions, kind: ParenKind, default: bool) -> bool {
    let key = match kind {
        ParenKind::If => "before_if_parentheses",
        ParenKind::While => "before_while_parentheses",
        ParenKind::For => "before_for_parentheses",
        ParenKind::ForEach => "before_foreach_parentheses",
        ParenKind::Switch => "before_switch_parentheses",
        ParenKind::Catch => "before_catch_parentheses",
        ParenKind::Using => "before_using_parentheses",
        ParenKind::Lock => "before_lock_parentheses",
        ParenKind::Fixed => "before_fixed_parentheses",
        ParenKind::Checked => "before_checked_parentheses",
        ParenKind::TypeOf => "before_typeof_parentheses",
        ParenKind::SizeOf => "before_sizeof_parentheses",
        ParenKind::Default => "before_default_parentheses",
        ParenKind::ArgumentList | ParenKind::AttributeArguments => "before_method_call_parentheses",
        ParenKind::ParameterList
        | ParenKind::BracketedParameterList
        | ParenKind::PrimaryConstructorParameterList => "before_method_parentheses",
        _ => return default,
    };
    rsharp_space(options, key, default)
}

fn within_paren_space(options: &FormatOptions, kind: ParenKind, default: bool) -> bool {
    let key = match kind {
        ParenKind::If => "within_if_parentheses",
        ParenKind::While => "within_while_parentheses",
        ParenKind::For => "within_for_parentheses",
        ParenKind::ForEach => "within_foreach_parentheses",
        ParenKind::Switch => "within_switch_parentheses",
        ParenKind::Catch => "within_catch_parentheses",
        ParenKind::Using => "within_using_parentheses",
        ParenKind::Lock => "within_lock_parentheses",
        ParenKind::Fixed => "within_fixed_parentheses",
        ParenKind::Checked => "within_checked_parentheses",
        ParenKind::TypeOf => "within_typeof_parentheses",
        ParenKind::SizeOf => "within_sizeof_parentheses",
        ParenKind::Default => "within_default_parentheses",
        ParenKind::ArgumentList
        | ParenKind::AttributeArguments
        | ParenKind::ParameterList
        | ParenKind::BracketedParameterList
        | ParenKind::PrimaryConstructorParameterList => return default,
        ParenKind::Parenthesized | ParenKind::Tuple => "within_parentheses",
        ParenKind::Cast => "between_typecast_parentheses",
        _ => return default,
    };
    rsharp_space(options, key, default)
}

/// Roslyn fallback for the space inside a parenthesis group.
fn paren_within_default(options: &FormatOptions, kind: ParenKind) -> bool {
    match kind {
        ParenKind::ArgumentList | ParenKind::AttributeArguments => {
            options.space.method_call_parameter_list_parentheses
        }
        ParenKind::ParameterList
        | ParenKind::BracketedParameterList
        | ParenKind::PrimaryConstructorParameterList => {
            options.space.method_declaration_parameter_list_parentheses
        }
        _ => options.space.between_parentheses,
    }
}

fn within_bracket_space(options: &FormatOptions, kind: BracketKind, default: bool) -> bool {
    let key = match kind {
        BracketKind::ElementAccess => "within_array_access_brackets",
        BracketKind::ArrayRank => "within_array_rank_brackets",
        BracketKind::Attribute => "within_attribute_brackets",
        BracketKind::CollectionExpression | BracketKind::ListPattern => {
            "within_list_pattern_brackets"
        }
        _ => return default,
    };
    rsharp_space(options, key, default)
}

/// Space after a prefix unary operator (`!x`, `-x`, `&x`, `*x`, `++x`).
fn unary_after_space(options: &FormatOptions, operator: &str) -> bool {
    let fallback = rsharp_space(options, "after_unary_operator", false);
    let key = match operator {
        "!" => "after_logical_not_op",
        "-" => "after_unary_minus_op",
        "+" => "after_unary_plus_op",
        "&" => "after_ampersand_op",
        "*" => "after_asterik_op",
        "++" | "--" => return rsharp_space(options, "near_postfix_and_prefix_op", false),
        _ => return fallback,
    };
    rsharp_space(options, key, fallback)
}

/// `using X = Y;` uses its own spacing preference for the `=`.
fn alias_eq_before(src: &str, tokens: &[Token], eq: usize) -> bool {
    eq >= 2 && tokens[eq - 2].text(src) == "using"
}

fn is_accessor_keyword(text: &str) -> bool {
    matches!(text, "get" | "set" | "init" | "add" | "remove")
}

fn in_accessor_list(layout: &Layout, tokens: &[Token], i: usize) -> bool {
    let open = layout.enclosing_open[i];
    open != usize::MAX && tokens[open].ast.brace == BraceKind::AccessorList
}

/// Space between a brace and the token on the other side of it.
fn brace_space_inside(
    tokens: &[Token],
    layout: &Layout,
    options: &FormatOptions,
    open: usize,
) -> bool {
    let close = layout.brace_match[open];
    let empty = close != usize::MAX
        && (close == open + 1 || tokens[open + 1..close].iter().all(Token::is_trivia));
    if empty {
        return rsharp_space(options, "within_empty_braces", true);
    }
    let key = match (tokens[open].ast.brace, tokens[open].ast.brace_owner) {
        (BraceKind::AccessorList, _) | (_, BraceOwner::Accessor) => "in_singleline_accessorholder",
        (_, BraceOwner::Lambda | BraceOwner::AnonymousMethod) => "in_singleline_anonymous_method",
        (
            _,
            BraceOwner::Method
            | BraceOwner::Constructor
            | BraceOwner::Destructor
            | BraceOwner::Operator
            | BraceOwner::LocalFunction,
        ) => "in_singleline_method",
        (
            BraceKind::Initializer
            | BraceKind::Pattern
            | BraceKind::SwitchExpression
            | BraceKind::Other
            | BraceKind::None,
            _,
        )
        | (_, BraceOwner::AnonymousType | BraceOwner::Initializer) => {
            "within_single_line_array_initializer_braces"
        }
        _ => return true,
    };
    rsharp_space(options, key, true)
}

/// Space between a keyword and a parenthesized tuple/expression that follows it.
fn keyword_paren_space(
    src: &str,
    tokens: &[Token],
    layout: &Layout,
    options: &FormatOptions,
    i: usize,
) -> bool {
    let keyword = tokens[i - 1].text(src);
    if matches!(
        keyword,
        "as" | "public"
            | "private"
            | "protected"
            | "internal"
            | "static"
            | "virtual"
            | "override"
            | "abstract"
            | "sealed"
            | "extern"
            | "unsafe"
            | "readonly"
            | "volatile"
            | "partial"
            | "async"
            | "const"
    ) {
        return rsharp_space(options, "between_keyword_and_type", true);
    }
    // `ref (int, int) x` declares a tuple type; `return (1, 2)` yields a tuple value.
    let close = layout.match_close[i];
    if close != usize::MAX && close + 1 < tokens.len() && is_word(&tokens[close + 1]) {
        return rsharp_space(options, "between_keyword_and_type", true);
    }
    rsharp_space(options, "between_keyword_and_expression", true)
}

fn space_between(
    src: &str,
    tokens: &[Token],
    layout: &Layout,
    options: &FormatOptions,
    i: usize,
) -> bool {
    let prev = &tokens[i - 1];
    let cur = &tokens[i];
    let pt = prev.text(src);
    let ct = cur.text(src);

    if prev.is_trivia() || cur.is_trivia() {
        if cur.kind == TokenKind::LineComment && cur.gap.newlines == 0 {
            return rsharp_space(options, "before_trailing_comment", true);
        }
        if prev.kind == TokenKind::BlockComment && cur.gap.newlines == 0 {
            if cur.ast.operator == OperatorKind::Binary {
                return binary_gap(options, ct, cur);
            }
            if matches!(ct, ")" | "]" | "," | ";" | ".") {
                return false;
            }
            if matches!(ct, "}" | "is" | "as" | "=>")
                || cur.ast.operator == OperatorKind::Ternary
                || cur.ast.colon == ColonKind::Ternary
                || is_binary_op(src, tokens, i)
            {
                return true;
            }
            let before = if i >= 2 { tokens[i - 2].text(src) } else { "" };
            // A comment at statement position is separated from the statement; elsewhere
            // the author's spacing is kept (`for ( /**/; …)`).
            if ct == "{"
                || cur.ast.stmt_start != StmtKind::None
                || matches!(before, ";" | "}" | ":")
            {
                return true;
            }
            return cur.gap.spaces > 0 || cur.gap.tabs > 0;
        }
        return true;
    }

    // `(x)+y`, `(x)*y` are ambiguous with casts to pointer/type; ReSharper keeps the
    // source spacing instead of guessing, so do the same.
    let ambiguous_after_cast = |idx: usize| {
        tokens.get(idx).is_some_and(|t| {
            matches!(t.text(src), "*" | "+" | "-" | "&" | "^")
                && t.ast.operator == OperatorKind::UnaryPrefix
                && idx > 0
                && tokens[idx - 1].text(src) == ")"
                && tokens[idx - 1].ast.paren == ParenKind::Cast
                && !tokens[idx - 1].ast.unambiguous_cast_type
        })
    };
    if ambiguous_after_cast(i) || ambiguous_after_cast(i - 1) {
        return cur.gap.spaces > 0 || cur.gap.tabs > 0;
    }

    // A numeric literal immediately followed by `.Member` lexes as `100.` + `Member`.
    if cur.kind == TokenKind::Ident && prev.kind == TokenKind::Number && pt.ends_with('.') {
        return false;
    }

    // `is { … } ? a : b` parses the `?` as plain punctuation; keep the source space.
    if ct == "?"
        && matches!(
            cur.ast.operator,
            OperatorKind::None | OperatorKind::Nullable
        )
        && pt == "}"
        && prev.ast.brace == BraceKind::Pattern
    {
        return cur.gap.spaces > 0 || cur.gap.tabs > 0;
    }

    if ct == "("
        && cur.ast.paren == ParenKind::TypedPositionalPattern
        && !matches!(pt, "var" | "nameof")
    {
        return !cur.gap.is_empty();
    }
    if prev.ast.operator == OperatorKind::RelationalPattern {
        return rsharp_space(
            options,
            "around_relational_op",
            options.space.around_binary_operators != crate::config::AroundBinary::None,
        );
    }
    if cur.ast.operator == OperatorKind::RelationalPattern
        && matches!(pt, "is" | "and" | "or" | "not" | "case")
    {
        return true;
    }
    if pt == "=>" || ct == "=>" {
        // A generic type arm needs a gap to keep the closer and arrow separate.
        if ct == "=>" && (pt.ends_with('>') || pt == "!") {
            return true;
        }
        return rsharp_space(options, "around_lambda_arrow", true);
    }

    // A range preserves spacing against its operands. For an omitted operand, the
    // surrounding delimiter, comma or operator supplies the spacing instead.
    if (ct == ".." && cur.ast.range_has_left) || (pt == ".." && prev.ast.range_has_right) {
        return cur.gap.spaces > 0 || cur.gap.tabs > 0;
    }
    if pt == ".." && !matches!(ct, "," | "]") {
        if prev.ast.operator == OperatorKind::Spread {
            return rsharp_space(options, "within_spread_pattern", true);
        }
        if prev.ast.operator == OperatorKind::SlicePattern {
            return matches!(ct, "[" | "{") || rsharp_space(options, "within_slice_pattern", true);
        }
    }

    if ct == "!" && cur.ast.operator == OperatorKind::UnaryPostfix {
        return !cur.gap.is_empty();
    }
    if prev.ast.operator == OperatorKind::UnaryPrefix {
        // Joining these pairs changes tokenization: `- -x` becomes `--x`.
        if matches!((pt, ct), ("-", "-" | "--") | ("+", "+" | "++") | ("&", "&")) {
            return true;
        }
        if matches!(pt, "~" | "^") {
            return !cur.gap.is_empty();
        }
        return unary_after_space(options, pt);
    }

    if ct == "{" {
        if cur.ast.brace == BraceKind::AccessorList {
            return rsharp_space(options, "before_singleline_accessorholder", true);
        }
        if pt == "[" {
            return within_bracket_space(options, prev.ast.bracket, false);
        }
        return true;
    }
    if pt == "{" {
        return brace_space_inside(tokens, layout, options, i - 1);
    }
    if ct == "}" {
        let open = layout.brace_match[i];
        if open != usize::MAX {
            return brace_space_inside(tokens, layout, options, open);
        }
        return true;
    }
    if pt == ";" && is_accessor_keyword(ct) && in_accessor_list(layout, tokens, i) {
        return rsharp_space(options, "between_accessors_in_singleline_property", true);
    }
    if pt == "}" {
        if matches!(ct, "?" | ":") {
            // Ternary/question and case-label colons are decided by the operator rules below.
        } else if is_accessor_keyword(ct) && in_accessor_list(layout, tokens, i) {
            return rsharp_space(options, "between_accessors_in_singleline_property", true);
        } else if ct == ";" {
            return rsharp_space(options, "before_semicolon", false);
        } else {
            return !matches!(ct, "," | ")" | "]" | "." | "?." | "!");
        }
    }

    // Preserve authored gaps at function-pointer delimiters, inside tuple types,
    // and before an explicit array dimension. Their contents still format normally.
    if (cur.ast.operator == OperatorKind::FunctionPointer
        && matches!(ct, "*" | "<" | ">" | ">>" | ">>>" | "[" | "]"))
        || (prev.ast.operator == OperatorKind::FunctionPointer && matches!(pt, "*" | "<" | "["))
        || (pt == "(" && prev.ast.paren == ParenKind::TupleType)
        || (ct == ")" && cur.ast.paren == ParenKind::TupleType)
        || cur.ast.sized_array_rank
    {
        return !cur.gap.is_empty();
    }
    if ct == "*" && cur.ast.operator == OperatorKind::Pointer {
        return rsharp_space(options, "before_pointer_asterik_declaration", false);
    }
    if pt == "?" && ct == "[" && cur.ast.bracket == BracketKind::ArrayRank {
        return prev.ast.operator != OperatorKind::Nullable
            || rsharp_space(options, "before_array_rank_brackets", false);
    }
    if layout.generic_open[i] {
        let key = if tokens[i].ast.angle == AngleKind::TypeParameterOpen {
            "before_type_parameter_angle"
        } else {
            "before_type_argument_angle"
        };
        return rsharp_space(options, key, false);
    }
    if layout.generic_close[i] {
        // Heuristic generic recovery cannot establish that joining these tokens is safe.
        let type_close = |t: &Token| {
            matches!(
                t.ast.angle,
                AngleKind::GenericClose | AngleKind::TypeParameterClose
            ) || t.ast.operator == OperatorKind::FunctionPointer
        };
        if layout.generic_close[i - 1] && !(type_close(prev) && type_close(cur)) {
            return true;
        }
        if pt == "<" && layout.generic_open[i - 1] {
            return false;
        }
        let key = if tokens[i].ast.angle == AngleKind::TypeParameterClose {
            "within_type_parameter_angles"
        } else {
            "within_type_argument_angles"
        };
        return rsharp_space(options, key, false);
    }
    if layout.generic_open[i - 1] {
        let key = if tokens[i - 1].ast.angle == AngleKind::TypeParameterOpen {
            "within_type_parameter_angles"
        } else {
            "within_type_argument_angles"
        };
        return rsharp_space(options, key, false);
    }
    if layout.generic_close[i - 1] {
        if ct == "(" {
            return paren_space(src, tokens, layout, options, i);
        }
        if ct == "[" && cur.ast.bracket == BracketKind::ArrayRank {
            return rsharp_space(options, "before_array_rank_brackets", false);
        }
        if ct == ";" {
            return rsharp_space(options, "before_semicolon", false);
        }
        return !matches!(ct, ")" | "]" | "[" | "," | "." | "?." | "?" | "!" | "->");
    }

    if matches!(pt, "." | "->" | "::" | "?." | "?[")
        || matches!(ct, "." | "->" | "::" | "?." | "?[")
    {
        if pt == "." || ct == "." {
            return rsharp_space(options, "around_dot", false);
        }
        if pt == "->" || ct == "->" {
            return rsharp_space(options, "around_arrow_op", false);
        }
        return false;
    }

    if (ct == "=" || pt == "=") && alias_eq_before(src, tokens, if ct == "=" { i } else { i - 1 }) {
        return rsharp_space(options, "around_alias_eq", true);
    }

    if (ct == "," && cur.ast.comma == CommaKind::InterpolationAlignment)
        || (pt == "," && prev.ast.comma == CommaKind::InterpolationAlignment)
    {
        return false;
    }
    if ct == "," {
        if pt == "[" && prev.ast.bracket == BracketKind::ArrayRank {
            return within_bracket_space(
                options,
                prev.ast.bracket,
                options.space.between_square_brackets,
            );
        }
        return options.space.before_comma;
    }
    if pt == "," {
        // A trailing comma in a collection expression or list pattern sits tight against
        // the closing bracket (`[1,]`), unlike `{ 1, }` where the brace spacing applies.
        if ct == "]" {
            let open = layout.enclosing_open[i];
            let kind = if open != usize::MAX {
                tokens[open].ast.bracket
            } else {
                BracketKind::None
            };
            return within_bracket_space(options, kind, options.space.between_square_brackets);
        }
        // Multidimensional array ranks keep tight commas when empty (`new int[,]`) but
        // separate dimension sizes (`new int[7, 5]`).
        if prev.ast.comma == CommaKind::ArrayRank {
            return !matches!(ct, "," | "]");
        }
        return options.space.after_comma;
    }

    if pt == ";" {
        if ct == ";" || ct == ")" {
            return false;
        }
        if prev.ast.semicolon == SemicolonKind::ForStatement {
            return options.space.after_semicolon_in_for;
        }
        if is_accessor_keyword(ct) && in_accessor_list(layout, tokens, i) {
            return rsharp_space(options, "between_accessors_in_singleline_property", true);
        }
        return true;
    }
    if ct == ";" {
        if pt == "(" || pt == ";" {
            return false;
        }
        if pt == ":" {
            return colon_after(prev, options);
        }
        if cur.ast.semicolon == SemicolonKind::ForStatement {
            return options.space.before_semicolon_in_for;
        }
        return rsharp_space(options, "before_semicolon", false);
    }

    if ct == ":" {
        return colon_before(cur, options);
    }
    if pt == ":" {
        return colon_after(prev, options);
    }

    if pt == "(" {
        if ct == ")" {
            return empty_paren_space(prev, options);
        }
        if prev.ast.paren == ParenKind::Cast {
            return rsharp_space(options, "between_typecast_parentheses", false);
        }
        if prev.ast.nameof_operand {
            return rsharp_space(options, "within_nameof_parentheses", false);
        }
        if i >= 2 && tokens[i - 2].text(src) == "new" {
            return rsharp_space(options, "within_new_parentheses", false);
        }
        let kind = prev.ast.paren;
        return within_paren_space(options, kind, paren_within_default(options, kind));
    }
    // `(T)x` — no space between the cast and its operand unless configured.
    if pt == ")" && prev.ast.paren == ParenKind::Cast {
        return options.space.after_cast;
    }
    // `(int, int)Method2()` — a cast is glued to the operand that follows it. A return-type
    // tuple in a declaration keeps its space because no expression starter precedes it.
    if pt == ")"
        && cur.kind == TokenKind::Ident
        && tokens.get(i + 1).is_some_and(|t| t.text(src) == "(")
        && paren_is_cast_like(src, tokens, layout, i - 1)
    {
        return options.space.after_cast;
    }
    if ct == ")" {
        if pt == "(" {
            return empty_paren_space(prev, options);
        }
        let open = layout.enclosing_open[i];
        if open != usize::MAX && open > 0 {
            let before_open = tokens[open - 1].text(src);
            if tokens[open].ast.nameof_operand {
                return rsharp_space(options, "within_nameof_parentheses", false);
            }
            if before_open == "new" {
                return rsharp_space(options, "within_new_parentheses", false);
            }
        }
        let kind = if open != usize::MAX {
            tokens[open].ast.paren
        } else {
            ParenKind::None
        };
        return within_paren_space(options, kind, paren_within_default(options, kind));
    }

    if pt == "[" {
        if ct == "]" {
            let key = match prev.ast.bracket {
                BracketKind::CollectionExpression | BracketKind::ListPattern => {
                    return rsharp_space(
                        options,
                        "within_list_pattern_brackets",
                        options.space.between_empty_square_brackets,
                    );
                }
                BracketKind::ArrayRank => "within_array_rank_empty_brackets",
                BracketKind::ElementAccess => "within_array_access_brackets",
                _ => return options.space.between_empty_square_brackets,
            };
            return rsharp_space(options, key, options.space.between_empty_square_brackets);
        }
        return within_bracket_space(
            options,
            prev.ast.bracket,
            options.space.between_square_brackets,
        );
    }
    if ct == "]" {
        if pt == "[" {
            return options.space.between_empty_square_brackets;
        }
        let open = layout.enclosing_open[i];
        let kind = if open != usize::MAX {
            tokens[open].ast.bracket
        } else {
            BracketKind::None
        };
        return within_bracket_space(options, kind, options.space.between_square_brackets);
    }
    if pt == "]" && prev.ast.bracket == BracketKind::Attribute {
        if cur.ast.bracket == BracketKind::Attribute {
            return rsharp_space(options, "between_attribute_sections", true);
        }
        if !matches!(ct, "," | ")" | "]" | ";" | "." | "?." | "(") {
            return rsharp_space(options, "after_attributes", true);
        }
    }
    if ct == "[" {
        if pt == "new" {
            return false;
        }
        if pt == "]" && prev.ast.bracket == BracketKind::Attribute {
            return true;
        }
        return match cur.ast.bracket {
            BracketKind::ElementAccess => {
                rsharp_space(options, "before_array_access_brackets", false)
            }
            BracketKind::ArrayRank => rsharp_space(options, "before_array_rank_brackets", false),
            BracketKind::Attribute => is_word(prev),
            BracketKind::Other => {
                // Tree-sitter sometimes parses `T x = [ … ]` as an element binding;
                // after an expression starter the `[` opens a collection.
                if matches!(
                    pt,
                    "=" | "(" | "," | "return" | "=>" | ":" | "[" | "{" | "?" | "??"
                ) {
                    true
                } else {
                    is_word(prev)
                }
            }
            BracketKind::CollectionExpression | BracketKind::ListPattern => {
                pt != "new" && !matches!(pt, "(" | "[" | "{" | "." | "?." | "!" | "~" | "->" | "::")
            }
            BracketKind::None => is_word(prev),
        };
    }

    if ct == "(" {
        // `operator ==(…)`: the operator keyword names the operator, it is not an operand.
        if is_binary_op(src, tokens, i - 1) && !(i >= 2 && tokens[i - 2].text(src) == "operator") {
            return binary_gap(options, pt, cur);
        }
        return paren_space(src, tokens, layout, options, i);
    }

    if ct == "?" {
        // `a?` with the member access on the next line.
        if tokens
            .get(i + 1)
            .is_some_and(|next| next.text(src) == "." && next.gap.newlines > 0)
        {
            return false;
        }
        return match cur.ast.operator {
            OperatorKind::Ternary => rsharp_space(
                options,
                "before_ternary_quest",
                options.space.before_question_in_conditional,
            ),
            OperatorKind::Nullable | OperatorKind::None => {
                rsharp_space(options, "before_nullable_mark", false)
            }
            _ => is_word(prev),
        };
    }
    if pt == "?" {
        // `x as Key? ?? fallback` keeps the coalescing operator separated.
        if cur.text(src) == "??" {
            return true;
        }
        if prev.ast.operator != OperatorKind::Ternary && is_binary_op(src, tokens, i) {
            return true;
        }
        return match prev.ast.operator {
            OperatorKind::Ternary => rsharp_space(
                options,
                "after_ternary_quest",
                options.space.after_question_in_conditional,
            ),
            OperatorKind::Nullable | OperatorKind::None => is_word(cur),
            _ => is_word(cur),
        };
    }

    if prev.ast.operator == OperatorKind::Pointer {
        return is_word(cur);
    }

    if is_prefix_unary(src, tokens, i) {
        if is_binary_op(src, tokens, i - 1) {
            return true;
        }
        return is_word(prev) || matches!(pt, ")" | "]" | "!");
    }
    if is_prefix_unary(src, tokens, i - 1) {
        return unary_after_space(options, pt);
    }
    if is_postfix_unary(src, tokens, i) {
        return rsharp_space(options, "near_postfix_and_prefix_op", false);
    }
    if is_postfix_unary(src, tokens, i - 1) {
        // `i++ == x`: the postfix operator still needs a space before a binary operator.
        // `x! with { … }`: the null-forgiving operator stays glued to `with`.
        return is_binary_op(src, tokens, i)
            || if matches!(ct, "with" | "switch") {
                // ReSharper keeps the author's gap between `!` and these contextual keywords.
                !cur.gap.is_empty()
            } else {
                is_word(cur)
            };
    }

    if pt == "operator" {
        return rsharp_space(options, "after_operator_keyword", true);
    }

    if is_binary_op(src, tokens, i) || is_binary_op(src, tokens, i - 1) {
        let operator = if is_binary_op(src, tokens, i) { ct } else { pt };
        return binary_gap(options, operator, cur);
    }

    if is_word(prev) || is_word(cur) {
        return true;
    }
    false
}

fn binary_gap(options: &FormatOptions, operator: &str, following: &Token) -> bool {
    binary_operator_space(options, operator).unwrap_or_else(|| {
        match options.space.around_binary_operators {
            crate::config::AroundBinary::BeforeAndAfter => true,
            crate::config::AroundBinary::None => false,
            crate::config::AroundBinary::Ignore => !following.gap.is_empty(),
        }
    })
}

#[allow(clippy::too_many_arguments)]
fn paren_space(
    src: &str,
    tokens: &[Token],
    layout: &Layout,
    options: &FormatOptions,
    i: usize,
) -> bool {
    let prev = &tokens[i - 1];
    let cur = &tokens[i];
    let pt = prev.text(src);
    let binary_before = is_binary_op(src, tokens, i - 1);

    if pt == "when" && i >= 2 && matches!(tokens[i - 2].text(src), ")" | "catch") {
        return true;
    }
    // A `(` behind a generic closer is a call or a declaration, whatever role recovery gives
    // it. An explicit-return-type lambda keeps a space after its return type.
    if i > 0 && layout.generic_close.get(i - 1) == Some(&true) {
        if cur.ast.lambda_parameter_list {
            return true;
        }
        let close = layout.match_close[i];
        let declaration = match cur.ast.paren {
            ParenKind::ParameterList
            | ParenKind::BracketedParameterList
            | ParenKind::PrimaryConstructorParameterList => true,
            ParenKind::ArgumentList => false,
            _ => {
                close != usize::MAX
                    && tokens
                        .get(close + 1)
                        .is_some_and(|after| matches!(after.text(src), "{" | "=>" | "where"))
            }
        };
        let kind = if declaration {
            ParenKind::ParameterList
        } else {
            ParenKind::ArgumentList
        };
        let default = if declaration {
            options.space.method_declaration_name_and_open_paren
        } else {
            options.space.method_call_name_and_open_paren
        };
        return before_paren_space(options, kind, default);
    }

    // Error recovery can tag the `(` of a control-flow header as a call or a parenthesized
    // expression; the reserved keyword decides its spacing then.
    if prev.kind == TokenKind::Keyword
        && matches!(
            pt,
            "if" | "while" | "for" | "foreach" | "switch" | "catch" | "using" | "lock" | "fixed"
        )
        && !matches!(
            cur.ast.paren,
            ParenKind::If
                | ParenKind::While
                | ParenKind::For
                | ParenKind::ForEach
                | ParenKind::Switch
                | ParenKind::Catch
                | ParenKind::Using
                | ParenKind::Lock
                | ParenKind::Fixed
                | ParenKind::Checked
        )
    {
        return options.space.after_keywords_in_control_flow;
    }
    if pt == "delegate" {
        // Anonymous method: `delegate(int x)`, never `delegate (int x)`.
        return false;
    }
    if cur.ast.nameof_operand {
        return rsharp_space(options, "before_nameof_parentheses", false);
    }
    if pt == "new" {
        // `new()` in a type-parameter constraint is never spaced.
        if cur.ast.paren == ParenKind::ConstructorConstraint {
            return false;
        }
        // `new (T a, T b)[…]` (tuple type) needs the space; target-typed `new()` has its
        // own preference; `new Foo(…)` and `new string(…)` do not.
        if cur.ast.paren == ParenKind::ArgumentList {
            return rsharp_space(options, "before_new_parentheses", false);
        }
        return true;
    }
    // A statement/expression directly after a control-flow header keeps a space.
    if prev.text(src) == ")"
        && matches!(
            prev.ast.paren,
            ParenKind::If
                | ParenKind::While
                | ParenKind::For
                | ParenKind::ForEach
                | ParenKind::Using
                | ParenKind::Lock
                | ParenKind::Fixed
                | ParenKind::Catch
                | ParenKind::Switch
        )
    {
        return true;
    }
    // Recovery can parse a tuple after a reserved keyword as an argument list.
    if matches!(
        pt,
        "return" | "throw" | "is" | "case" | "out" | "in" | "ref"
    ) {
        return keyword_paren_space(src, tokens, layout, options, i);
    }
    // In recovered syntax these parentheses may have no role. Use the keyword
    // defaults there. A parsed call or declaration can use a contextual keyword as its name.
    if matches!(cur.ast.paren, ParenKind::None | ParenKind::Other)
        && prev.kind == TokenKind::Keyword
    {
        if matches!(
            pt,
            "if" | "while" | "for" | "foreach" | "switch" | "catch" | "using" | "lock" | "fixed"
        ) {
            return options.space.after_keywords_in_control_flow;
        }
        if matches!(
            pt,
            "typeof" | "sizeof" | "default" | "checked" | "unchecked" | "extension"
        ) {
            return false;
        }
    }
    if pt == "var"
        && matches!(
            cur.ast.paren,
            ParenKind::TuplePattern | ParenKind::TypedPositionalPattern
        )
    {
        return true;
    }
    if matches!(cur.ast.paren, ParenKind::None | ParenKind::Other)
        && matches!(prev.kind, TokenKind::Ident)
    {
        return options.space.method_call_name_and_open_paren;
    }

    match cur.ast.paren {
        ParenKind::ArgumentList | ParenKind::AttributeArguments => {
            let empty = tokens.get(i + 1).is_some_and(|t| t.text(src) == ")");
            if empty {
                return rsharp_space(
                    options,
                    "before_empty_method_call_parentheses",
                    options.space.method_call_name_and_open_paren,
                );
            }
            before_paren_space(
                options,
                cur.ast.paren,
                options.space.method_call_name_and_open_paren,
            )
        }
        ParenKind::ParameterList
        | ParenKind::BracketedParameterList
        | ParenKind::PrimaryConstructorParameterList => {
            let empty = tokens.get(i + 1).is_some_and(|t| t.text(src) == ")");
            if empty {
                return rsharp_space(
                    options,
                    "before_empty_method_parentheses",
                    options.space.method_declaration_name_and_open_paren,
                );
            }
            before_paren_space(
                options,
                cur.ast.paren,
                options.space.method_declaration_name_and_open_paren,
            )
        }
        ParenKind::ConstructorInitializer | ParenKind::ConstructorConstraint => false,
        ParenKind::If
        | ParenKind::While
        | ParenKind::For
        | ParenKind::ForEach
        | ParenKind::Switch
        | ParenKind::Catch
        | ParenKind::Using
        | ParenKind::Lock
        | ParenKind::Fixed => before_paren_space(
            options,
            cur.ast.paren,
            options.space.after_keywords_in_control_flow,
        ),
        ParenKind::Checked | ParenKind::TypeOf | ParenKind::SizeOf | ParenKind::Default => {
            before_paren_space(options, cur.ast.paren, false)
        }
        ParenKind::TypedPositionalPattern => !cur.gap.is_empty(),
        ParenKind::Cast | ParenKind::Parenthesized | ParenKind::Tuple | ParenKind::TuplePattern => {
            if prev.kind == TokenKind::Keyword {
                return keyword_paren_space(src, tokens, layout, options, i);
            }
            // Deliberately ignore `is_word(prev)`: a `(` right after an identifier is a
            // call/declaration that tree-sitter sometimes mislabels as a cast, and the
            // difference would make a second formatting pass change the output.
            binary_before || matches!(pt, "?" | ":" | "??" | "=>")
        }
        ParenKind::None | ParenKind::Other | ParenKind::TupleType => {
            if prev.kind == TokenKind::Keyword {
                return keyword_paren_space(src, tokens, layout, options, i);
            }
            binary_before || is_word(prev) || matches!(pt, "?" | ":" | "??" | "=>")
        }
    }
}

/// Whether the `(` or `)` at `index` delimit a cast. Tree-sitter mislabels casts as
/// parenthesised expressions or parameter lists depending on the surrounding code, so a
/// parenthesised type in expression position is treated as one.
fn paren_is_cast_like(src: &str, tokens: &[Token], layout: &Layout, index: usize) -> bool {
    let open = if tokens[index].text(src) == ")" {
        layout.enclosing_open[index]
    } else {
        index
    };
    if open == usize::MAX || open == 0 {
        return false;
    }
    if tokens[open].ast.paren == ParenKind::Cast {
        return true;
    }
    if !matches!(
        tokens[open].ast.paren,
        ParenKind::None
            | ParenKind::Other
            | ParenKind::TupleType
            | ParenKind::ParameterList
            | ParenKind::ArgumentList
    ) {
        return false;
    }
    matches!(
        tokens[open - 1].text(src),
        "=" | "("
            | "["
            | ","
            | "return"
            | "throw"
            | "=>"
            | "??"
            | "?"
            | ":"
            | "&&"
            | "||"
            | "+"
            | "-"
            | "*"
            | "/"
            | "%"
            | "!"
            | "is"
            | "case"
            | "out"
            | "ref"
            | "in"
    )
}

fn is_word(token: &Token) -> bool {
    matches!(
        token.kind,
        TokenKind::Ident
            | TokenKind::Keyword
            | TokenKind::Number
            | TokenKind::String
            | TokenKind::Char
    )
}

fn empty_paren_space(open: &Token, options: &FormatOptions) -> bool {
    match open.ast.paren {
        ParenKind::ArgumentList => options.space.method_call_empty_parameter_list_parentheses,
        ParenKind::ParameterList | ParenKind::PrimaryConstructorParameterList => {
            options
                .space
                .method_declaration_empty_parameter_list_parentheses
        }
        _ => options.space.between_parentheses,
    }
}

fn colon_before(token: &Token, options: &FormatOptions) -> bool {
    match token.ast.colon {
        ColonKind::BaseList => options.space.before_colon_in_inheritance,
        ColonKind::Ternary => rsharp_space(
            options,
            "before_ternary_colon",
            options.space.before_colon_in_conditional,
        ),
        ColonKind::SwitchLabel => rsharp_space(options, "before_colon_in_case", false),
        ColonKind::AttributeTarget => rsharp_space(options, "before_attribute_colon", false),
        ColonKind::Constraint => {
            rsharp_space(options, "before_type_parameter_constraint_colon", true)
        }
        ColonKind::ConstructorInitializer => true,
        ColonKind::NamedArgument | ColonKind::Label | ColonKind::Pattern => false,
        ColonKind::None | ColonKind::Other => false,
    }
}

fn colon_after(token: &Token, options: &FormatOptions) -> bool {
    match token.ast.colon {
        ColonKind::BaseList => options.space.after_colon_in_inheritance,
        ColonKind::Ternary => rsharp_space(
            options,
            "after_ternary_colon",
            options.space.after_colon_in_conditional,
        ),
        ColonKind::SwitchLabel => rsharp_space(options, "after_colon_in_case", true),
        ColonKind::AttributeTarget => rsharp_space(options, "after_attribute_colon", true),
        ColonKind::Constraint => {
            rsharp_space(options, "after_type_parameter_constraint_colon", true)
        }
        ColonKind::NamedArgument | ColonKind::Pattern | ColonKind::ConstructorInitializer => true,
        ColonKind::Label => true,
        ColonKind::None | ColonKind::Other => true,
    }
}

fn brace_category(layout: &Layout, tokens: &[Token], i: usize) -> BraceCategory {
    let token = &tokens[i];
    // The accessor list of a property/indexer/event is the *accessor owner* brace;
    // `accessor_declaration_braces` only covers the bodies of the accessors themselves.
    if token.ast.brace == BraceKind::AccessorList {
        return BraceCategory::Properties;
    }
    // The block that opens a `case` section has its own brace option.
    if token.ast.brace == BraceKind::Block && token.ast.switch_section_block_first {
        let open = layout.enclosing_open[i];
        if open != usize::MAX && tokens[open].ast.brace == BraceKind::SwitchStatement {
            return BraceCategory::CaseBlocks;
        }
    }
    if token.ast.brace == BraceKind::SwitchExpression {
        return BraceCategory::Control;
    }
    match token.ast.brace_owner {
        BraceOwner::Method
        | BraceOwner::Constructor
        | BraceOwner::Destructor
        | BraceOwner::Operator => BraceCategory::Methods,
        BraceOwner::LocalFunction => BraceCategory::LocalFunctions,
        BraceOwner::Accessor => BraceCategory::Accessors,
        BraceOwner::Lambda => BraceCategory::Lambdas,
        BraceOwner::AnonymousMethod => BraceCategory::AnonymousMethods,
        BraceOwner::Type | BraceOwner::Enum | BraceOwner::Namespace => BraceCategory::Types,
        BraceOwner::Property => BraceCategory::Properties,
        BraceOwner::AnonymousType => BraceCategory::AnonymousTypes,
        BraceOwner::Initializer => BraceCategory::Initializers,
        BraceOwner::Control
        | BraceOwner::SwitchExpression
        | BraceOwner::Pattern
        | BraceOwner::Other
        | BraceOwner::None => BraceCategory::Control,
    }
}

fn is_binary_op(source: &str, tokens: &[Token], i: usize) -> bool {
    let Some(token) = tokens.get(i) else {
        return false;
    };
    if token.ast.operator == OperatorKind::Binary {
        return true;
    }
    if matches!(token.text(source), "<" | ">")
        && token.ast.angle == crate::syntax::AngleKind::Operator
    {
        // A relational `<`/`>` that tree-sitter reports as an angle operator.
        return true;
    }
    if token.ast.operator != OperatorKind::None {
        return false;
    }
    let text = token.text(source);
    if matches!(
        text,
        "=" | "+="
            | "-="
            | "*="
            | "/="
            | "%="
            | "&="
            | "|="
            | "^="
            | "<<="
            | ">>="
            | ">>>="
            | "??="
            | "=="
            | "!="
            | "<="
            | ">="
            | "&&"
            | "||"
            | "??"
            | "=>"
    ) {
        return true;
    }
    if matches!(text, "<" | ">" | "<=" | ">=") {
        // Relational pattern operators after `and`/`or`/`is`/`not`.
        if i > 0
            && matches!(
                tokens[i - 1].text(source),
                "and" | "or" | "not" | "is" | "when"
            )
        {
            return true;
        }
    }
    if matches!(
        text,
        "+" | "-" | "*" | "/" | "%" | "&" | "|" | "^" | "<<" | ">>" | ">>>" | ">"
    ) {
        return i > 0 && is_value_like(source, tokens, i - 1);
    }
    if text == "<" {
        return i > 0
            && is_value_like(source, tokens, i - 1)
            && tokens.get(i + 1).is_some_and(|_| true);
    }
    false
}

fn is_value_like(source: &str, tokens: &[Token], i: usize) -> bool {
    let token = &tokens[i];
    if matches!(
        token.kind,
        TokenKind::Ident | TokenKind::Number | TokenKind::String | TokenKind::Char
    ) {
        return true;
    }
    if token.kind == TokenKind::Keyword {
        return matches!(
            token.text(source),
            "this" | "base" | "true" | "false" | "null" | "default" | "value" | "field" | "partial"
        );
    }
    matches!(token.text(source), ")" | "]" | "}" | ">")
}

fn is_prefix_unary(source: &str, tokens: &[Token], i: usize) -> bool {
    let Some(token) = tokens.get(i) else {
        return false;
    };
    if token.ast.operator == OperatorKind::UnaryPrefix {
        return true;
    }
    if token.ast.operator != OperatorKind::None {
        return false;
    }
    let text = token.text(source);
    if !matches!(text, "+" | "-" | "!" | "~" | "++" | "--" | "*" | "&" | "^") {
        return false;
    }
    if matches!(text, "++" | "--") {
        return !(i > 0 && is_value_like(source, tokens, i - 1));
    }
    if text == "!" {
        // `!` is prefix unless it directly follows a value and is followed by an operator,
        // close delimiter or separator (the null-forgiving operator).
        if i > 0 && is_value_like(source, tokens, i - 1) {
            let next = tokens.get(i + 1).map(|t| t.text(source));
            if matches!(
                next,
                Some(";" | "," | ")" | "]" | "." | "?." | "=" | "=>" | "}" | ":")
            ) {
                return false;
            }
        }
        return true;
    }
    if text == "~" {
        // `~` is only ever the prefix (bitwise complement or destructor marker).
        return true;
    }
    i == 0 || !is_value_like(source, tokens, i - 1)
}

fn is_postfix_unary(source: &str, tokens: &[Token], i: usize) -> bool {
    let Some(token) = tokens.get(i) else {
        return false;
    };
    if token.ast.operator == OperatorKind::UnaryPostfix {
        return true;
    }
    if token.ast.operator != OperatorKind::None {
        return false;
    }
    let text = token.text(source);
    if matches!(text, "++" | "--") {
        return i > 0 && is_value_like(source, tokens, i - 1);
    }
    if text == "!" {
        return i > 0
            && is_value_like(source, tokens, i - 1)
            && !is_prefix_unary(source, tokens, i);
    }
    false
}

fn output_eol(source: &str, options: &FormatOptions) -> &'static str {
    match options.end_of_line {
        EndOfLine::Auto => detect_eol(source).unwrap_or("\n"),
        EndOfLine::Lf => "\n",
        EndOfLine::Crlf => "\r\n",
        EndOfLine::Cr => "\r",
    }
}

fn finish_output(mut out: String, eol: &str, has_bom: bool, options: &FormatOptions) -> String {
    if options.insert_final_newline {
        if !out.is_empty() && !out.ends_with(eol) {
            out.push_str(eol);
        }
    } else {
        while out.ends_with('\n') || out.ends_with('\r') {
            out.pop();
        }
    }

    let want_bom = options.prefer_bom.unwrap_or(has_bom);
    if want_bom && !out.starts_with('\u{feff}') {
        out.insert(0, '\u{feff}');
    } else if !want_bom && out.starts_with('\u{feff}') {
        out.remove(0);
    }
    out
}

/// Spaces/tabs representing a visual column, honouring the configured indent unit.
pub(crate) fn indent_columns(options: &FormatOptions, columns: usize) -> String {
    match options.indent_unit() {
        IndentUnit::Spaces(_) => " ".repeat(columns),
        IndentUnit::Tabs => {
            let width = options.tab_width.max(1);
            let tabs = columns / width;
            let spaces = columns % width;
            "\t".repeat(tabs) + &" ".repeat(spaces)
        }
    }
}

/// The width in columns of the leading whitespace of `line`, and what follows it.
pub(crate) fn split_margin<'t>(line: &'t str, options: &FormatOptions) -> (i32, &'t str) {
    let tab = i32::try_from(options.tab_width.max(1)).unwrap_or(4);
    let mut columns = 0;
    for (pos, ch) in line.char_indices() {
        match ch {
            ' ' => columns += 1,
            '\t' => columns += tab - columns % tab,
            _ => return (columns, &line[pos..]),
        }
    }
    (columns, "")
}

fn is_doc_comment(text: &str) -> bool {
    text.starts_with("///") && !text.starts_with("////")
}

fn detect_eol(source: &str) -> Option<&'static str> {
    let bytes = source.as_bytes();
    for (i, byte) in bytes.iter().enumerate() {
        match byte {
            b'\n' => return Some("\n"),
            b'\r' => {
                if bytes.get(i + 1) == Some(&b'\n') {
                    return Some("\r\n");
                }
                return Some("\r");
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fmt(source: &str) -> String {
        format_source(source, &FormatOptions::default()).output
    }

    #[test]
    fn formats_simple_class() {
        let source = "class A{public void M(){int x=1;if(x>0){Console.WriteLine(x);}else{x=-1;}}}";
        let output = fmt(source);
        assert_eq!(
            output,
            "class A\n{\n    public void M()\n    {\n        int x = 1;\n        if (x > 0)\n        {\n            Console.WriteLine(x);\n        }\n        else\n        {\n            x = -1;\n        }\n    }\n}"
        );
    }

    #[test]
    fn preserves_single_line_accessor_lists() {
        // ReSharper's Reformat Code profile keeps accessor lists inline but expands
        // statement blocks (verified against jb cleanupcode 2026.2.4.1).
        let source = "class A { public int X { get; set; } public void M() { return; } }";
        let output = fmt(source);
        assert!(output.contains("public int X { get; set; }"), "{output}");
        assert!(
            output.contains("public void M()\n    {\n        return;\n    }"),
            "{output}"
        );
    }

    #[test]
    fn spaces_generics_and_nullable() {
        let source = "class A{List<Dictionary<int,string>>? F;void M(int?x){var y=x??0;var z=x is{Length:1};}}";
        let output = fmt(source);
        assert!(
            output.contains("List<Dictionary<int, string>>? F;"),
            "{output}"
        );
        assert!(output.contains("void M(int? x)"), "{output}");
        assert!(output.contains("x ?? 0"), "{output}");
        assert!(output.contains("x is { Length: 1 }"), "{output}");
    }

    #[test]
    fn formats_switch_statement_and_expression() {
        let source = "class A{int M(int x){switch(x){case 1:return 2;default:break;}return x switch{1=>10,_=>20};}}";
        let output = fmt(source);
        assert!(
            output.contains(
                "switch (x)\n        {\n            case 1: return 2;\n            default: break;\n        }"
            ),
            "{output}"
        );
        assert!(output.contains("x switch { 1 => 10, _ => 20 }"), "{output}");
    }

    #[test]
    fn formats_initializers_and_collection_expressions() {
        let source =
            "class A{void M(){var a=new[]{1,2,3};var b=new List<int>{1,2};var c=new C{A=1,B=2};}}";
        let output = fmt(source);
        assert!(output.contains("new[] { 1, 2, 3 }"), "{output}");
        assert!(output.contains("new List<int> { 1, 2 }"), "{output}");
        assert!(output.contains("new C { A = 1, B = 2 }"), "{output}");
    }

    #[test]
    fn handles_comments_and_directives() {
        let source = "#nullable enable\nclass A{// hi\nvoid M(){/* x */int y=1;}}";
        let output = fmt(source);
        assert!(
            output.starts_with("#nullable enable\nclass A\n{\n"),
            "{output}"
        );
        assert!(output.contains("// hi\n"), "{output}");
        assert!(output.contains("/* x */\n        int y = 1;"), "{output}");
    }

    #[test]
    fn is_idempotent() {
        let sources = [
            "class A{public void M(){int x=1;if(x>0){x++;}else{x--;}}}",
            "using System;\nnamespace N;\nrecord R(int X);\n",
            "class A{void M(){var s=$\"x={1+2}\";var r=\"\"\"raw\"\"\";}}",
            "class A{void M(){for(int i=0;i<10;i++){}}while(true){}do{}while(false);}}",
        ];
        for source in sources {
            let once = fmt(source);
            let twice = fmt(&once);
            assert_eq!(once, twice, "not idempotent for {source:?}");
        }
    }

    #[test]
    fn wraps_long_argument_lists() {
        let source = "class A { void M() { SomeMethodCall(argumentNumberOne, argumentNumberTwo, argumentNumberThree, argumentNumberFour, argumentNumberFive, argumentNumberSix, argumentNumberSeven, argumentNumberEight); } }";
        let output = fmt(source);
        assert!(
            output.lines().all(|line| line.chars().count() <= 120),
            "{output}"
        );
        assert!(
            output.contains(", \n") || output.contains(",\n"),
            "expected a wrapped argument list: {output}"
        );
        let twice = fmt(&output);
        assert_eq!(output, twice, "wrapping must be idempotent");
        let report = crate::verify::verify_source(source, &FormatOptions::default());
        assert!(report.lossless, "wrapping must be lossless");
    }

    #[test]
    fn wraps_long_assignments_and_operators() {
        let source = "class A { void M() { var result = firstOperand + secondOperand + thirdOperand + fourthOperand + fifthOperand + sixthOperand + seventhOperand + eighthOperand; } }";
        let output = fmt(source);
        assert!(
            output.lines().all(|line| line.chars().count() <= 120),
            "{output}"
        );
        assert!(output.contains("\n"), "{output}");
        assert_eq!(output, fmt(&output), "wrapping must be idempotent");
    }

    #[test]
    fn wrapping_can_be_disabled() {
        let source = "class A { void M() { SomeMethodCall(argumentNumberOne, argumentNumberTwo, argumentNumberThree, argumentNumberFour, argumentNumberFive, argumentNumberSix); } }";
        let mut options = FormatOptions::default();
        options.wrap.enabled = false;
        let output = format_source(source, &options).output;
        assert!(
            output.contains("SomeMethodCall(argumentNumberOne, argumentNumberTwo"),
            "{output}"
        );
    }

    #[test]
    fn preserves_all_tokens() {
        let cases = [
            "class A{void M(){var x=\"a\\\"b\";}}",
            "class A{void M(){var x=@\"a\"\"b\";}}",
            "class A{void M(){var x=\"\"\"\n  raw \"quoted\"\n  \"\"\";}}",
            "class A{void M(){var x=$@\"{1}\";}}",
            "class A{void M(){var x=$ \"\"\";{a} \"\"\";}}",
            "#if DEBUG\nclass A{#endif\n}",
        ];
        for source in cases {
            let report = crate::verify::verify_source(source, &FormatOptions::default());
            assert!(report.lossless, "token mismatch for {source:?}");
        }
    }

    #[test]
    fn preserves_malformed_directives_when_layout_adds_parse_errors() {
        // Reduced from a generated Razor file with a misplaced #endif.
        let source = "class C\n{\n    void M()\n    {\n#if false\n}\n@{ #endif }\n    }\n}\n";
        let options = FormatOptions::default();
        let report = crate::verify::verify_source(source, &options);
        assert!(report.input_parse_errors > 0);
        assert!(report.ok, "{}", report.summary());
    }

    #[test]
    fn preserves_parse_errors() {
        let source = "class A { void M( { int x = ; }";
        let output = fmt(source);
        assert!(lex(&output).errors.is_empty());
    }
}
