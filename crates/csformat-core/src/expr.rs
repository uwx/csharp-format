//! Token-level expression structure.
//!
//! Continuation lines are indented and chopped relative to whole expressions: a tree of
//! binary operators, a call chain, a conditional. Tree-sitter misplaces the boundaries of
//! exactly these (`a is null && b?.c == d` parses as `a is ((null && b)?.c == d)`), so they
//! are recovered from operator precedence over the classified token stream instead.

use crate::lexer::{Token, TokenKind};
use crate::syntax::{
    BraceKind, BraceOwner, BracketKind, ColonKind, OperatorKind, ParenKind, StmtKind,
};

/// Kind of an expression that is laid out as a unit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FrameKind {
    /// A `?:` expression.
    Conditional,
    /// A tree of binary operators; continuation operators align with its start.
    Binary,
    /// A chain of member accesses, calls and element accesses.
    Chain,
    /// An `is` test or a combination of patterns.
    Pattern,
    /// A tuple literal.
    Tuple,
    /// The parenthesised header of a statement.
    Header,
    /// The arguments of a call that are broken at a comma. Opened by the emitter.
    List,
}

/// Token range `start..end` of one expression.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ExprFrame {
    pub start: usize,
    pub end: usize,
    pub kind: FrameKind,
    /// Broken at one of its own break points: a chain before a dot, a conditional before
    /// its `?`, a tuple after a comma, a binary expression next to an operator.
    pub broken: bool,
    pub anchor: BinaryAnchor,
}

/// What the lines of a broken binary expression align with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BinaryAnchor {
    /// Its first operand.
    Start,
    /// Its first operator, when only the next one starts a line.
    Operator(usize),
    /// The chain it is an operand of when that is broken too, else nothing: it is indented
    /// from the expression around it.
    Outer,
    /// The chain it is an operand of, whether that is broken or not.
    Enclosing,
}

/// Expression structure of a token stream.
pub(crate) struct Expressions {
    /// Frames in source order, enclosing frames first.
    pub frames: Vec<ExprFrame>,
    /// Binary operators between two operands.
    pub binary_operator: Vec<bool>,
    /// For each binary operator, the token range of the chain of equally binding operators
    /// it belongs to.
    pub binary_chain: Vec<(usize, usize)>,
    /// Member-access dots in front of the first call of a chain, which stay on its line.
    pub head_dot: Vec<bool>,
    /// Dots of a member access without any call (`Kind.Value`), broken only as a last resort.
    pub plain_dot: Vec<bool>,
    /// For the `?` and `:` of a conditional: its token range and whether it is a rung of a
    /// ladder.
    pub conditional: Vec<Option<(usize, usize, bool)>>,
    /// Binary operators of a chain that spans lines.
    pub multiline_binary: Vec<bool>,
    /// `?` and `:` tokens of conditionals chopped onto lines of their own.
    pub chopped_ternary: Vec<bool>,
    /// The `:` of conditionals that end their line, with the next rung of a ladder below.
    pub trailing_colon: Vec<bool>,
    /// Tokens written on the wrong side of a `?` or `:` break, which join the line above.
    pub misplaced_break: Vec<bool>,
}

#[derive(Clone, Copy)]
struct Conditional {
    start: usize,
    end: usize,
    question: usize,
    colon: usize,
    /// The conditional this one is the `:` branch of.
    ladder_parent: Option<usize>,
    ladder_child: Option<usize>,
}

/// An expression being read.
#[derive(Default)]
struct Expr {
    start: Option<usize>,
    operators: Vec<(usize, u8)>,
    operand: Option<usize>,
    dotted: bool,
    broken: bool,
    /// The expression sits behind an `=>` or `=` of its branch.
    introduced: bool,
    branch: Branch,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Branch {
    #[default]
    None,
    Then(usize),
    Else(usize),
}

/// The content of one pair of delimiters.
struct Level {
    open: usize,
    /// Innermost last: a conditional's condition stays below its current branch.
    exprs: Vec<Expr>,
    /// A comma of the level is followed by a line break.
    broken: bool,
}

struct Reader<'a> {
    source: &'a str,
    break_before_ternary: bool,
    /// Chopped binary expressions start their lines with the operator.
    operators_lead: bool,
    with_ends: &'a [Option<usize>],
    tokens: &'a [Token],
    levels: Vec<Level>,
    frames: Vec<ExprFrame>,
    conditionals: Vec<Conditional>,
    out: Expressions,
}

/// Precedence class of a binary operator, tightest first. Operators of one class form a
/// single chain.
fn precedence(operator: &str) -> u8 {
    match operator {
        "*" | "/" | "%" => 1,
        "+" | "-" => 2,
        "<<" | ">>" | ">>>" => 3,
        "<" | ">" | "<=" | ">=" | "is" | "as" | "and" | "or" => 4,
        "==" | "!=" => 5,
        "&" => 6,
        "^" => 7,
        "|" => 8,
        "&&" => 9,
        "||" => 10,
        _ => 11,
    }
}

/// Whether the token at `i` ends the expression before it and is not part of one itself.
fn is_boundary(token: &Token, text: &str) -> bool {
    match text {
        "," | ";" => true,
        ":" => token.ast.colon != ColonKind::Ternary,
        "return" | "in" | "when" | "case" | "yield" | "else" | "do" => {
            token.kind == TokenKind::Keyword || text == "when"
        }
        "from" | "where" | "select" | "orderby" | "let" | "join" | "on" | "equals" | "into"
        | "group" | "by" => token.ast.in_query,
        _ => false,
    }
}

/// Whether the `(` at `open` starts the header of a statement or an exception filter, whose
/// content aligns with its first token.
pub(crate) fn is_statement_header(source: &str, tokens: &[Token], open: usize) -> bool {
    matches!(
        tokens[open].ast.paren,
        ParenKind::If
            | ParenKind::While
            | ParenKind::ForEach
            | ParenKind::Switch
            | ParenKind::Using
            | ParenKind::Lock
            | ParenKind::Fixed
    ) || (open > 0 && tokens[open - 1].text(source) == "when")
}

/// Whether the token introduces a value inside an expression: a lambda body, an assigned
/// value, a range end, a by-reference argument.
fn introduces_value(token: &Token, text: &str) -> bool {
    match text {
        "=" | "=>" | "+=" | "-=" | "*=" | "/=" | "%=" | "&=" | "|=" | "^=" | "<<=" | ">>="
        | ">>>=" | "??=" | ".." => true,
        "ref" | "out" => token.kind == TokenKind::Keyword,
        _ => false,
    }
}

impl Reader<'_> {
    fn text(&self, i: usize) -> &str {
        self.tokens[i].text(self.source)
    }

    fn spans_lines(&self, start: usize, end: usize) -> bool {
        let last = &self.tokens[end - 1];
        let breaks = last.text(self.source).matches('\n').count();
        last.line as usize + breaks > self.tokens[start].line as usize
    }

    /// The expression being read, started when there is none.
    fn top(&mut self) -> &mut Expr {
        if self.levels.is_empty() {
            self.push_level(usize::MAX);
        }
        let last = self.levels.len() - 1;
        let exprs = &mut self.levels[last].exprs;
        if exprs.is_empty() {
            exprs.push(Expr::default());
        }
        let last = exprs.len() - 1;
        &mut exprs[last]
    }

    fn push_level(&mut self, open: usize) {
        self.levels.push(Level {
            open,
            exprs: Vec::new(),
            broken: false,
        });
    }

    /// Close the operand being read; `end` is the token after it.
    fn finish_operand(&mut self, end: usize) {
        let expr = self.top();
        let (start, dotted, broken) = (expr.operand.take(), expr.dotted, expr.broken);
        expr.dotted = false;
        expr.broken = false;
        if let Some(start) = start
            && dotted
        {
            self.mark_head_dots(start, end);
            self.frames.push(ExprFrame {
                start,
                end,
                kind: FrameKind::Chain,
                broken,
                anchor: BinaryAnchor::Start,
            });
        }
    }

    /// Classify the dots of the chain `start..end` in front of its first call.
    fn mark_head_dots(&mut self, start: usize, end: usize) {
        let mut depth = 0usize;
        let mut dots = Vec::new();
        for i in start..end {
            match self.text(i) {
                "(" if depth == 0 && self.tokens[i].ast.paren == ParenKind::ArgumentList => {
                    for dot in dots {
                        self.out.head_dot[dot] = true;
                    }
                    return;
                }
                "(" | "[" | "?[" | "{" => depth += 1,
                ")" | "]" | "}" => depth = depth.saturating_sub(1),
                "." | "?." | "->" if depth == 0 => dots.push(i),
                _ => {}
            }
        }
        for dot in dots {
            self.out.plain_dot[dot] = true;
        }
    }

    /// Close the binary expression being read, keeping its start.
    fn finish_binary(&mut self, end: usize) {
        self.finish_operand(end);
        let expr = self.top();
        let operators = std::mem::take(&mut expr.operators);
        let Some(start) = expr.start else {
            return;
        };
        // Grouping parentheses inside a pattern are part of the pattern.
        let grouped = self.levels.last().is_some_and(|level| {
            level.open != usize::MAX
                && level.open > 0
                && matches!(self.text(level.open - 1), "is" | "not" | "and" | "or")
        });
        if !grouped
            && operators
                .iter()
                .any(|&(operator, _)| matches!(self.text(operator), "is" | "as" | "and" | "or"))
        {
            self.frames.push(ExprFrame {
                start,
                end,
                kind: FrameKind::Pattern,
                broken: false,
                anchor: BinaryAnchor::Start,
            });
        }
        for (index, &(operator, class)) in operators.iter().enumerate() {
            if matches!(self.text(operator), "is" | "as" | "and" | "or") {
                continue;
            }
            // The chain reaches to the nearest operators that bind looser.
            let from = operators[..index]
                .iter()
                .rev()
                .find(|&&(_, other)| other > class)
                .and_then(|&(other, _)| {
                    (other + 1..operator).find(|&next| !self.tokens[next].is_trivia())
                })
                .unwrap_or(start);
            let to = operators[index + 1..]
                .iter()
                .find(|&&(_, other)| other > class)
                .map_or(end, |&(other, _)| other);
            self.out.binary_operator[operator] = true;
            self.out.binary_chain[operator] = (from, to);
        }
        // Every chain of equally binding operators is laid out on its own.
        let mut chains: Vec<(usize, usize)> = Vec::new();
        for &(operator, _) in &operators {
            let chain = self.out.binary_chain[operator];
            if !self.out.binary_operator[operator] || chains.contains(&chain) {
                continue;
            }
            chains.push(chain);
            let members: Vec<usize> = operators
                .iter()
                .map(|&(member, _)| member)
                .filter(|&member| {
                    self.out.binary_operator[member] && self.out.binary_chain[member] == chain
                })
                .collect();
            let multiline = self.stays_multiline(chain.0, chain.1);
            for &member in &members {
                self.out.multiline_binary[member] = multiline;
            }
            let (broken, anchor) = self.binary_anchor(&members, chain == (start, end));
            self.frames.push(ExprFrame {
                start: chain.0,
                end: chain.1,
                kind: FrameKind::Binary,
                broken,
                anchor,
            });
        }
    }

    /// Whether the line break in front of `i` is removed because operators start lines.
    fn joins_operand(&self, i: usize) -> bool {
        self.operators_lead
            && i > 0
            && self.out.binary_operator[i - 1]
            && !self.tokens[i].is_trivia()
    }

    /// Whether `start..end` spans lines once misplaced breaks behind operators are gone.
    fn stays_multiline(&self, start: usize, end: usize) -> bool {
        self.spans_lines(start, end)
            && (start..end).any(|i| {
                (i > start && self.tokens[i].gap.newlines > 0 && !self.joins_operand(i))
                    || self.text(i).contains('\n')
            })
    }

    /// Whether the chain with these operators is broken next to one of them, and what its
    /// lines align with. `whole` tells whether it is the whole expression.
    fn binary_anchor(&self, operators: &[usize], whole: bool) -> (bool, BinaryAnchor) {
        let newline = |i: usize| {
            self.tokens
                .get(i)
                .is_some_and(|token| token.gap.newlines > 0)
        };
        let Some(index) = operators.iter().position(|&operator| {
            newline(operator) || (newline(operator + 1) && !self.joins_operand(operator + 1))
        }) else {
            return (false, BinaryAnchor::Start);
        };
        let broken = operators[index];
        if !newline(broken) {
            let anchor = if whole {
                BinaryAnchor::Start
            } else {
                BinaryAnchor::Enclosing
            };
            return (true, anchor);
        }
        // Runs of one operator nest to the left; a different one starts over.
        let run = operators[..index]
            .iter()
            .rev()
            .take_while(|&&operator| self.text(operator) == self.text(broken))
            .count();
        // `??` nests to the right instead, so a later one is an operand of its own.
        let coalescing = self.text(broken) == "??";
        let anchor = if coalescing && index > 0 {
            BinaryAnchor::Outer
        } else if run == 1 {
            BinaryAnchor::Operator(operators[index - 1])
        } else if whole {
            BinaryAnchor::Start
        } else {
            BinaryAnchor::Outer
        };
        (true, anchor)
    }

    /// End the expressions of the current level above the first `keep` before token `end`.
    fn finish_level(&mut self, keep: usize, end: usize) {
        while self
            .levels
            .last()
            .is_some_and(|level| level.exprs.len() > keep)
        {
            self.finish_binary(end);
            let expr = self
                .levels
                .last_mut()
                .and_then(|level| level.exprs.pop())
                .unwrap_or_default();
            if let Branch::Else(conditional) = expr.branch {
                self.conditionals[conditional].end = end;
            }
        }
    }

    fn read(&mut self, i: usize, binary: bool) {
        let tokens = self.tokens;
        let token = &tokens[i];
        let text = token.text(self.source);
        if is_boundary(token, text) {
            self.finish_level(0, i);
            return;
        }
        if introduces_value(token, text) {
            // The value is an expression of its own inside the current branch.
            self.finish_binary(i);
            let expr = self.top();
            expr.start = None;
            expr.introduced = true;
            return;
        }
        if text == "?" && token.ast.operator == OperatorKind::Ternary {
            self.finish_binary(i);
            let index = self.conditionals.len();
            let expr = self.top();
            let start = expr.start.unwrap_or(i);
            let ladder_parent = match expr.branch {
                Branch::Else(parent) if !expr.introduced => Some(parent),
                _ => None,
            };
            if let Some(parent) = ladder_parent {
                self.conditionals[parent].ladder_child = Some(index);
            }
            self.conditionals.push(Conditional {
                start,
                end: usize::MAX,
                question: i,
                colon: usize::MAX,
                ladder_parent,
                ladder_child: None,
            });
            self.push_branch(Branch::Then(index));
            return;
        }
        if text == ":" {
            // Only a ternary colon is left here; it ends the expressions of its `?` branch.
            let branch = self.levels.last().and_then(|level| {
                level
                    .exprs
                    .iter()
                    .enumerate()
                    .rev()
                    .find_map(|(depth, expr)| match expr.branch {
                        Branch::Then(index) => Some((depth, index)),
                        _ => None,
                    })
            });
            if let Some((depth, index)) = branch {
                self.finish_level(depth, i);
                self.conditionals[index].colon = i;
                self.push_branch(Branch::Else(index));
            }
            return;
        }
        let has_operand = self.top().operand.is_some();
        if has_operand && (binary || matches!(text, "is" | "as" | "and" | "or")) {
            self.finish_operand(i);
            self.top().operators.push((i, precedence(text)));
            return;
        }
        let prefix = matches!(text, "await" | "throw" | "not")
            || token.ast.operator == OperatorKind::UnaryPrefix;
        let newline = token.gap.newlines > 0;
        if text == "with"
            && let Some(end) = self.with_ends[i]
            && let Some(start) = self.top().operand
        {
            // The target spans lines: it is a chain of its own inside the `with` expression.
            self.finish_operand(i);
            self.top().operand = Some(start);
            self.frames.push(ExprFrame {
                start,
                end,
                kind: FrameKind::Chain,
                broken: true,
                anchor: BinaryAnchor::Start,
            });
            return;
        }
        let expr = self.top();
        expr.start.get_or_insert(i);
        if !prefix {
            expr.operand.get_or_insert(i);
        }
        if matches!(text, "." | "?." | "?[") || text == "with" {
            expr.dotted = true;
            expr.broken |= newline;
        }
    }

    fn push_branch(&mut self, branch: Branch) {
        if let Some(level) = self.levels.last_mut() {
            level.exprs.push(Expr {
                branch,
                ..Expr::default()
            });
        }
    }

    /// Token `i` closes the current level.
    fn close_level(&mut self, i: usize) {
        self.finish_level(0, i);
        let Some(level) = self.levels.pop() else {
            return;
        };
        if level.open == usize::MAX {
            return;
        }
        let open = &self.tokens[level.open].ast;
        if open.paren == ParenKind::Tuple {
            self.frames.push(ExprFrame {
                start: level.open,
                end: i,
                kind: FrameKind::Tuple,
                broken: level.broken,
                anchor: BinaryAnchor::Start,
            });
        }
        let header = is_statement_header(self.source, self.tokens, level.open);
        if header {
            // Its content aligns with the token after the parenthesis.
            self.frames.push(ExprFrame {
                start: level.open + 1,
                end: i,
                kind: FrameKind::Header,
                broken: false,
                anchor: BinaryAnchor::Start,
            });
        }
        // Most closers belong to an operand of the enclosing expression; statement headers,
        // attributes and blocks end whatever came before them.
        let ends = match self.text(i) {
            ")" => header || matches!(open.paren, ParenKind::For | ParenKind::Catch),
            "]" => open.bracket == BracketKind::Attribute,
            _ => match open.brace {
                BraceKind::Initializer | BraceKind::Pattern | BraceKind::SwitchExpression => false,
                BraceKind::Block => !matches!(
                    open.brace_owner,
                    BraceOwner::Lambda | BraceOwner::AnonymousMethod
                ),
                _ => true,
            },
        };
        if ends {
            self.finish_level(0, i + 1);
        }
    }

    /// Whether a conditional is broken anywhere but on the wrong side of its operators.
    fn conditional_spans_lines(&self, conditional: &Conditional) -> bool {
        let operators = [conditional.question, conditional.colon];
        (conditional.start..conditional.end).any(|j| {
            let token = &self.tokens[j];
            let misplaced = operators.iter().any(|&operator| {
                if self.break_before_ternary {
                    j == operator + 1
                } else {
                    j == operator
                }
            });
            (j > conditional.start && token.gap.newlines > 0 && (!misplaced || token.is_trivia()))
                || token.text(self.source).contains('\n')
        })
    }

    /// Lay out the `:` of a rung in a ladder that keeps every `?` next to its condition. The
    /// colons end their lines unless the author started a line with one of them.
    fn break_ladder(&mut self, index: usize) {
        let mut root = index;
        while let Some(parent) = self.conditionals[root].ladder_parent {
            root = parent;
        }
        let rungs: Vec<Conditional> =
            std::iter::successors(Some(root), |&rung| self.conditionals[rung].ladder_child)
                .map(|rung| self.conditionals[rung])
                .collect();
        let conditional = self.conditionals[index];
        // A break behind a `?` is taken back.
        let after = conditional.question + 1;
        if self.tokens.get(after).is_some_and(|next| !next.is_trivia()) {
            self.out.misplaced_break[after] = true;
        }
        let broken = |i: usize| {
            self.tokens
                .get(i)
                .is_some_and(|token| token.gap.newlines > 0)
        };
        let (start, end) = (self.conditionals[root].start, self.conditionals[root].end);
        let multiline = (start..end).any(|j| {
            (j > start
                && broken(j)
                && (self.tokens[j].is_trivia() || !rungs.iter().any(|rung| rung.question + 1 == j)))
                || self.text(j).contains('\n')
        });
        if !multiline {
            return;
        }
        let colon = conditional.colon;
        if conditional.ladder_child.is_none() && !broken(colon) && !broken(colon + 1) {
            return;
        }
        if rungs.iter().any(|rung| broken(rung.colon)) {
            self.out.chopped_ternary[colon] = true;
        } else if self
            .tokens
            .get(colon + 1)
            .is_some_and(|next| !next.is_trivia())
        {
            self.out.trailing_colon[colon] = true;
        }
    }

    fn chop_conditionals(&mut self) {
        // In source order, so a ladder is visited from its first rung down.
        let count = self.conditionals.len();
        let multiline: Vec<bool> = self
            .conditionals
            .iter()
            .map(|conditional| {
                conditional.end != usize::MAX
                    && if conditional.ladder_parent.is_some() || conditional.ladder_child.is_some()
                    {
                        self.spans_lines(conditional.start, conditional.end)
                    } else {
                        self.conditional_spans_lines(conditional)
                    }
            })
            .collect();
        let mut compact = vec![false; count];
        for index in 0..count {
            let conditional = self.conditionals[index];
            if conditional.colon == usize::MAX || conditional.end == usize::MAX {
                continue;
            }
            // Only a ladder (`a ? x : b ? y : z`) may keep every `?` next to its condition
            // and break at `:` alone; any other conditional that spans lines is chopped,
            // and with it every rung below.
            compact[index] = conditional
                .ladder_parent
                .is_some_and(|parent| compact[parent])
                || (conditional.ladder_child.is_some()
                    && std::iter::successors(Some(index), |&rung| {
                        self.conditionals[rung].ladder_child
                    })
                    .all(|rung| self.tokens[self.conditionals[rung].question].gap.newlines == 0));
            let chop = !compact[index]
                && (multiline[index]
                    || conditional.ladder_parent.is_some_and(|parent| {
                        self.out.chopped_ternary[self.conditionals[parent].colon]
                    }));
            self.frames.push(ExprFrame {
                start: conditional.start,
                end: conditional.end,
                kind: FrameKind::Conditional,
                broken: chop,
                anchor: BinaryAnchor::Start,
            });
            let ladder = conditional.ladder_parent.is_some() || conditional.ladder_child.is_some();
            for token in [conditional.question, conditional.colon] {
                self.out.conditional[token] = Some((conditional.start, conditional.end, ladder));
            }
            if !ladder {
                for operator in [conditional.question, conditional.colon] {
                    let misplaced = operator + usize::from(self.break_before_ternary);
                    self.out.misplaced_break[misplaced] = !self.tokens[misplaced].is_trivia();
                }
            }
            if chop {
                self.out.chopped_ternary[conditional.question] = true;
                self.out.chopped_ternary[conditional.colon] = true;
            } else if compact[index] && self.break_before_ternary {
                self.break_ladder(index);
            } else if multiline[index] {
                // A ladder written with trailing colons keeps them.
                let leading = self
                    .tokens
                    .get(conditional.colon + 1)
                    .is_none_or(|next| next.gap.newlines == 0);
                self.out.chopped_ternary[conditional.colon] = leading
                    && (self.tokens[conditional.colon].gap.newlines > 0
                        || conditional
                            .ladder_child
                            .is_some_and(|child| multiline[child]));
            }
        }
    }
}

/// Recover the expression structure of `tokens`.
///
/// `with_ends` holds, for each `with` whose target spans lines, the end of its expression.
/// `is_binary` tells whether a token can be a binary operator; `generic_open` and
/// `generic_close` mark type argument lists, which are read as part of a name.
pub(crate) fn read(
    source: &str,
    tokens: &[Token],
    break_before_ternary: bool,
    operators_lead: bool,
    with_ends: &[Option<usize>],
    generic_open: &[bool],
    generic_close: &[bool],
    is_binary: impl Fn(usize) -> bool,
) -> Expressions {
    let n = tokens.len();
    let mut reader = Reader {
        source,
        break_before_ternary,
        operators_lead,
        with_ends,
        tokens,
        levels: Vec::new(),
        frames: Vec::new(),
        conditionals: Vec::new(),
        out: Expressions {
            frames: Vec::new(),
            binary_operator: vec![false; n],
            binary_chain: vec![(0, 0); n],
            head_dot: vec![false; n],
            plain_dot: vec![false; n],
            conditional: vec![None; n],
            multiline_binary: vec![false; n],
            chopped_ternary: vec![false; n],
            trailing_colon: vec![false; n],
            misplaced_break: vec![false; n],
        },
    };
    let mut angles = 0usize;
    for i in 0..n {
        let token = &tokens[i];
        if token.is_trivia() || token.kind == TokenKind::Directive {
            continue;
        }
        let text = token.text(source);
        if token.ast.stmt_start != StmtKind::None && !matches!(text, "{" | "}") {
            reader.finish_level(0, i);
        }
        if generic_open[i] {
            angles += 1;
            continue;
        }
        if generic_close[i] {
            angles = angles.saturating_sub(text.len());
            continue;
        }
        if matches!(text, ";" | "{" | "}") {
            angles = 0;
        }
        match text {
            "(" | "[" | "?[" | "{" => {
                reader.read(i, false);
                reader.push_level(i);
            }
            ")" | "]" | "}" => reader.close_level(i),
            _ if angles > 0 => {}
            _ => {
                if text == ","
                    && tokens.get(i + 1).is_some_and(|next| next.gap.newlines > 0)
                    && let Some(level) = reader.levels.last_mut()
                {
                    level.broken = true;
                }
                reader.read(i, is_binary(i));
            }
        }
    }
    while !reader.levels.is_empty() {
        reader.finish_level(0, n);
        reader.levels.pop();
    }
    reader.chop_conditionals();
    let mut frames = reader.frames;
    // Enclosing frames first; of two equal ranges the looser construct encloses the other.
    frames.sort_by_key(|frame| {
        (
            frame.start,
            std::cmp::Reverse(frame.end),
            match frame.kind {
                FrameKind::Header => 0,
                FrameKind::Conditional => 1,
                FrameKind::Pattern => 2,
                FrameKind::Binary => 3,
                FrameKind::Chain => 4,
                FrameKind::Tuple => 5,
                FrameKind::List => 6,
            },
        )
    });
    reader.out.frames = frames;
    reader.out
}
