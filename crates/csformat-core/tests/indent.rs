//! Granular ReSharper `indent_*` / `outdent_*` behaviour, verified against the ReSharper
//! CLI (`Built-in: Reformat Code`, ReSharper 2026.2).

use std::path::Path;

use csformat_core::config::apply_key;
use csformat_core::{FormatOptions, format_source};

fn options(keys: &[&str]) -> FormatOptions {
    let mut options = FormatOptions::default();
    options.insert_final_newline = false;
    let mut applied = Vec::new();
    for entry in keys {
        let (key, value) = entry.split_once('=').expect("key = value");
        apply_key(
            &mut options,
            &format!("resharper_csharp_{}", key.trim()),
            value.trim(),
            Path::new(".editorconfig"),
            &mut applied,
        );
    }
    options
}

fn check(source: &str, keys: &[&str], expected: &str) {
    let output = format_source(source, &options(keys)).output;
    assert_eq!(output, expected.trim_end_matches('\n'), "keys: {keys:?}");
}

#[test]
fn indent_inside_namespace() {
    let source = "namespace N\n{\n    class C\n    {\n    }\n}\n";
    check(source, &[], source);
    check(
        source,
        &["indent_inside_namespace = false"],
        "namespace N\n{\nclass C\n{\n}\n}\n",
    );
}

#[test]
fn preprocessor_indent_styles() {
    let source = "class C\n{\n#if DEBUG\n    int x;\n#endif\n#region R\n    int y;\n#endregion\n#pragma warning disable CS0169\n    int w;\n}\n";
    // Defaults: `#if`/`#pragma` at column zero, `#region` indented with the code, and the
    // region body padded with one blank line on each side.
    check(
        source,
        &[],
        "class C\n{\n#if DEBUG\n    int x;\n#endif\n\n    #region R\n\n    int y;\n\n    #endregion\n\n#pragma warning disable CS0169\n    int w;\n}\n",
    );
    check(
        source,
        &[
            "indent_preprocessor_if = usual_indent",
            "indent_preprocessor_other = usual_indent",
        ],
        "class C\n{\n    #if DEBUG\n    int x;\n    #endif\n\n    #region R\n\n    int y;\n\n    #endregion\n\n    #pragma warning disable CS0169\n    int w;\n}\n",
    );
    check(
        source,
        &["indent_preprocessor_region = outdent"],
        "class C\n{\n#if DEBUG\n    int x;\n#endif\n\n#region R\n\n    int y;\n\n#endregion\n\n#pragma warning disable CS0169\n    int w;\n}\n",
    );
}

#[test]
fn indent_type_constraints() {
    let source = "class D<T>\n    where T : class\n{\n}\n";
    check(source, &[], source);
    check(
        source,
        &["indent_type_constraints = false"],
        "class D<T>\nwhere T : class\n{\n}\n",
    );
}

#[test]
fn outdent_statement_labels() {
    let source = "class C\n{\n    void M()\n    {\n        start:\n        goto start;\n    }\n}\n";
    check(source, &[], source);
    check(
        source,
        &["outdent_statement_labels = true"],
        "class C\n{\n    void M()\n    {\n    start:\n        goto start;\n    }\n}\n",
    );
}

#[test]
fn nested_loop_statements_are_not_indented_by_default() {
    let source = "class C\n{\n    void M()\n    {\n        for (int i = 0; i < 1; i++)\n            for (int j = 0; j < 1; j++)\n                while (true)\n                    M();\n    }\n}\n";
    let expected = "class C\n{\n    void M()\n    {\n        for (int i = 0; i < 1; i++)\n        for (int j = 0; j < 1; j++)\n            while (true)\n                M();\n    }\n}\n";
    check(source, &[], expected);
    check(
        source,
        &["indent_nested_for_stmt = true"],
        "class C\n{\n    void M()\n    {\n        for (int i = 0; i < 1; i++)\n            for (int j = 0; j < 1; j++)\n                while (true)\n                    M();\n    }\n}\n",
    );
}

#[test]
fn nested_statements_of_other_kinds_stay_indented() {
    let source = "class C\n{\n    void M()\n    {\n        if (a)\n            if (b)\n                M();\n    }\n}\n";
    check(source, &[], source);
}

#[test]
fn raw_literal_string_indent_styles() {
    let source =
        "class C\n{\n    void M()\n    {\n        var s = \"\"\"\ntext\n\"\"\";\n    }\n}\n";
    check(
        source,
        &[],
        "class C\n{\n    void M()\n    {\n        var s = \"\"\"\n                text\n                \"\"\";\n    }\n}\n",
    );
    check(
        source,
        &["indent_raw_literal_string = indent"],
        "class C\n{\n    void M()\n    {\n        var s = \"\"\"\n            text\n            \"\"\";\n    }\n}\n",
    );
    check(
        source,
        &["indent_raw_literal_string = do_not_change"],
        source,
    );
}

#[test]
fn embedded_control_characters_survive_line_ending_conversion() {
    let source = "class C{string S()=>\"a\u{1}b\"; /* a\u{1}b */}";
    let mut options = options(&[]);
    options.end_of_line = csformat_core::config::EndOfLine::Crlf;
    let result = format_source(source, &options).output;
    assert!(result.contains("\r\n"));
    assert!(result.contains("\"a\u{1}b\""));
    assert!(result.contains("/* a\u{1}b */"));
}

#[test]
fn raw_string_alignment_uses_utf16_columns_and_tab_stops() {
    let source = "class C\n{\n\tstring M() => F(\"😀\", \"\"\"\n\t\tX\n\t\t\"\"\");\n}";
    let mut options = options(&[]);
    options.indent_style = csformat_core::config::IndentStyle::Tab;
    let expected = "class C\n{\n\tstring M() => F(\"😀\", \"\"\"\n\t                      X\n\t                      \"\"\");\n}";
    assert_eq!(format_source(source, &options).output, expected);
}

#[test]
fn linq_clauses_indent_from_the_statement() {
    let source = "class C\n{\n    void M()\n    {\n        var q = from x in xs\n                where x > 0\n                select x;\n    }\n}\n";
    let expected = "class C\n{\n    void M()\n    {\n        var q = from x in xs\n            where x > 0\n            select x;\n    }\n}\n";
    check(source, &[], expected);
}

#[test]
fn continuous_indent_multiplier_scales_continuations() {
    let source =
        "class C\n{\n    void M()\n    {\n        Foo(Bar(Baz(1,\n            2)));\n    }\n}\n";
    check(source, &[], source);
    check(
        source,
        &["continuous_indent_multiplier = 2"],
        "class C\n{\n    void M()\n    {\n        Foo(Bar(Baz(1,\n                2)));\n    }\n}\n",
    );
}

#[test]
fn binary_chains_align_at_the_expression_start() {
    let source = "class C\n{\n    int M()\n    {\n        var v = 1\n            + 2\n            + 3;\n    }\n}\n";
    let expected = "class C\n{\n    int M()\n    {\n        var v = 1\n                + 2\n                + 3;\n    }\n}\n";
    check(source, &[], expected);
    check(
        source,
        &["align_multiline_binary_expressions_chain = false"],
        "class C\n{\n    int M()\n    {\n        var v = 1\n            + 2\n            + 3;\n    }\n}\n",
    );
    check(
        source,
        &["outdent_binary_ops = true"],
        "class C\n{\n    int M()\n    {\n        var v = 1\n              + 2\n              + 3;\n    }\n}\n",
    );
}

#[test]
fn call_chains_align_when_asked() {
    let source = "class C\n{\n    int M(int a)\n    {\n        var w = a\n            .ToString()\n            .Length;\n    }\n}\n";
    check(source, &[], source);
    check(
        source,
        &["align_multiline_calls_chain = true"],
        "class C\n{\n    int M(int a)\n    {\n        var w = a\n                .ToString()\n                .Length;\n    }\n}\n",
    );
    check(
        source,
        &["outdent_dots = true"],
        "class C\n{\n    int M(int a)\n    {\n        var w = a\n           .ToString()\n           .Length;\n    }\n}\n",
    );
}

#[test]
fn conditional_members_and_indexers_use_separate_alignment() {
    let source =
        "class C\n{\n    object Get(dynamic a) => a\n       ?.F\n       ?.F\n       ?[0];\n}";
    let mut options = options(&["align_multiline_calls_chain = true"]);
    options.indent_style = csformat_core::config::IndentStyle::Tab;
    assert_eq!(
        format_source(source, &options).output,
        "class C\n{\n\tobject Get(dynamic a) => a\n\t                         ?.F\n\t                         ?.F\n\t\t                         ?[0];\n}"
    );
    options.indent.outdent_dots = true;
    options.indent_style = csformat_core::config::IndentStyle::Space;
    assert_eq!(
        format_source(source, &options).output,
        "class C\n{\n    object Get(dynamic a) => a\n                           ?.F\n                           ?.F\n                                 ?[0];\n}"
    );
}

#[test]
fn broken_for_headers_align_under_the_first_token() {
    let source = "class C
{
    void M()
    {
        for (var i = 0;
            i < 1;
            i++)
        {
        }
    }
}
";
    let expected = "class C
{
    void M()
    {
        for (var i = 0;
             i < 1;
             i++)
        {
        }
    }
}
";
    check(source, &[], expected);
}

#[test]
fn aligned_base_lists_line_up_under_the_first_entry() {
    let source = "class D
    : A,
        B
{
}
";
    check(source, &[], source);
    check(
        source,
        &["align_multiline_extends_list = true"],
        "class D
    : A,
      B
{
}
",
    );
}

#[test]
fn tabular_alignment_of_fields_and_variables() {
    let source = "class C\n{\n    int a = 1;\n    int bb = 2;\n    string ccc = \"x\";\n\n    void M()\n    {\n        int x = 1;\n        int yyyy = 2;\n    }\n}\n";
    check(source, &[], source);
    check(
        source,
        &["int_align_fields = true"],
        "class C\n{\n    int    a   = 1;\n    int    bb  = 2;\n    string ccc = \"x\";\n\n    void M()\n    {\n        int x = 1;\n        int yyyy = 2;\n    }\n}\n",
    );
    check(
        source,
        &["int_align_variables = true"],
        "class C\n{\n    int a = 1;\n    int bb = 2;\n    string ccc = \"x\";\n\n    void M()\n    {\n        int x    = 1;\n        int yyyy = 2;\n    }\n}\n",
    );
}

#[test]
fn tabular_alignment_of_assignments_and_binary_expressions() {
    let source = "class C\n{\n    void M()\n    {\n        a = 3;\n        bb = 4;\n        var v = 1 + 2;\n        var wwww = 3 + 4;\n    }\n}\n";
    check(source, &[], source);
    check(
        source,
        &["int_align_assignments = true"],
        "class C\n{\n    void M()\n    {\n        a  = 3;\n        bb = 4;\n        var v = 1 + 2;\n        var wwww = 3 + 4;\n    }\n}\n",
    );
    check(
        source,
        &["int_align_binary_expressions = true"],
        "class C\n{\n    void M()\n    {\n        a = 3;\n        bb = 4;\n        var v = 1    + 2;\n        var wwww = 3 + 4;\n    }\n}\n",
    );
}

#[test]
fn tabular_alignment_of_properties() {
    let source = "class C\n{\n    int P1 { get; set; }\n    int PPPP { get; set; }\n}\n";
    check(
        source,
        &["int_align_properties = true"],
        "class C\n{\n    int P1   { get; set; }\n    int PPPP { get; set; }\n}\n",
    );
}

#[test]
fn per_category_brace_placement() {
    let source =
        "namespace N\n{\n    class C\n    {\n        void M()\n        {\n        }\n    }\n}\n";
    check(
        source,
        &["invocable_declaration_braces = end_of_line"],
        "namespace N\n{\n    class C\n    {\n        void M() {\n        }\n    }\n}\n",
    );
    check(
        source,
        &["type_declaration_braces = end_of_line"],
        "namespace N {\n    class C {\n        void M()\n        {\n        }\n    }\n}\n",
    );
    check(
        source,
        &[
            "type_declaration_braces = end_of_line",
            "invocable_declaration_braces = next_line",
        ],
        "namespace N {\n    class C {\n        void M()\n        {\n        }\n    }\n}\n",
    );
}

#[test]
fn simple_accessor_bodies_collapse_or_expand() {
    let collapsed = "class C\n{\n    int P\n    {\n        get { return 1; }\n    }\n}\n";
    check(collapsed, &[], collapsed);
    check(
        collapsed,
        &["place_simple_accessor_on_single_line = false"],
        "class C\n{\n    int P\n    {\n        get\n        {\n            return 1;\n        }\n    }\n}\n",
    );
    let expanded = "class C\n{\n    int P\n    {\n        get\n        {\n            return 1;\n        }\n    }\n}\n";
    check(expanded, &[], collapsed);
}

#[test]
fn accessor_with_multiline_invocation_stays_expanded() {
    let source = "class C\n{\n    Point Center\n    {\n        get\n        {\n            return new Point(\n                X + (Width / 2),\n                Y + (Height / 2)\n            );\n        }\n    }\n}\n";
    let malformed = "class C\n{\n    Point Center\n    {\n        get { return new Point(\n                X + (Width / 2),\n                Y + (Height / 2)\n            ); }\n    }\n}\n";
    check(source, &[], source);
    check(malformed, &[], source);
}

#[test]
fn ternary_in_multiline_argument_is_indented_from_condition() {
    let source = "class C\n{\n    void M()\n    {\n        Show(\n            text: () => condition\n            ? \"yes\" : \"no\"\n        );\n    }\n}\n";
    let expected = "class C\n{\n    void M()\n    {\n        Show(\n            text: () => condition\n                ? \"yes\" : \"no\"\n        );\n    }\n}\n";
    check(source, &[], expected);
    check(expected, &[], expected);
}

#[test]
fn bodyless_accessor_holders_are_joined() {
    let source = "class C\n{\n    int P\n    {\n        get;\n    }\n}\n";
    check(source, &[], "class C\n{\n    int P { get; }\n}\n");
    check(
        source,
        &["place_abstract_accessorholder_on_single_line = false"],
        source,
    );
}

#[test]
fn simple_accessor_holders_join_when_asked() {
    let source = "class C\n{\n    int Q { get { return 1; } }\n}\n";
    check(
        source,
        &[],
        "class C\n{\n    int Q\n    {\n        get { return 1; }\n    }\n}\n",
    );
    check(
        source,
        &["place_simple_accessorholder_on_single_line = true"],
        source,
    );
}

#[test]
fn simple_anonymous_methods_collapse_or_expand() {
    let with_body = "class C\n{\n    void M()\n    {\n        System.Action f = delegate\n        {\n            M();\n        };\n    }\n}\n";
    check(
        with_body,
        &[],
        "class C\n{\n    void M()\n    {\n        System.Action f = delegate { M(); };\n    }\n}\n",
    );
    let inline =
        "class C\n{\n    void M()\n    {\n        System.Action f = delegate { M(); };\n    }\n}\n";
    check(
        inline,
        &["place_simple_anonymousmethod_on_single_line = false"],
        with_body,
    );
}

#[test]
fn simple_method_bodies_collapse_when_asked() {
    let source = "class C\n{\n    void M()\n    {\n        P = 1;\n    }\n\n    int P;\n}\n";
    check(source, &[], source);
    check(
        source,
        &["place_simple_method_on_single_line = true"],
        "class C\n{\n    void M() { P = 1; }\n\n    int P;\n}\n",
    );
}

#[test]
fn embedded_block_placement() {
    let source = "class C\n{\n    void M(int a)\n    {\n        if (a > 0)\n        {\n            M(a);\n        }\n    }\n}\n";
    check(source, &[], source);
    let inline = "class C\n{\n    void M(int a)\n    {\n        if (a > 0) { M(a); }\n    }\n}\n";
    check(
        inline,
        &[],
        "class C\n{\n    void M(int a)\n    {\n        if (a > 0)\n        {\n            M(a);\n        }\n    }\n}\n",
    );
    check(
        inline,
        &["place_simple_embedded_block_on_same_line = true"],
        inline,
    );
}

#[test]
fn attribute_placement_options() {
    let source = "class C\n{\n    [My] int f;\n\n    [My]\n    void M()\n    {\n    }\n}\n";
    check(source, &[], source);
    check(
        source,
        &["place_field_attribute_on_same_line = never"],
        "class C\n{\n    [My]\n    int f;\n\n    [My]\n    void M()\n    {\n    }\n}\n",
    );
    check(
        source,
        &["place_method_attribute_on_same_line = always"],
        "class C\n{\n    [My] int f;\n\n    [My] void M()\n    {\n    }\n}\n",
    );
}

#[test]
fn type_constraints_move_down_when_asked() {
    let same_line = "class C<T> where T : class\n{\n}\n";
    let moved = "class C<T>\n    where T : class\n{\n}\n";
    check(same_line, &[], same_line);
    check(
        same_line,
        &["place_type_constraints_on_same_line = false"],
        moved,
    );
    check(moved, &[], moved);
    check(
        moved,
        &["place_type_constraints_on_same_line = true"],
        moved,
    );
}

#[test]
fn constructor_initializer_moves_down_when_asked() {
    let same_line = "class C\n{\n    C() : base()\n    {\n    }\n}\n";
    let moved = "class C\n{\n    C()\n        : base()\n    {\n    }\n}\n";
    check(same_line, &[], same_line);
    check(
        same_line,
        &["place_constructor_initializer_on_same_line = false"],
        moved,
    );
    check(moved, &[], moved);
    check(
        moved,
        &["place_constructor_initializer_on_same_line = true"],
        moved,
    );
}

#[test]
fn comment_after_left_brace_stays_when_allowed() {
    let source = "class C\n{\n    void M(int a)\n    {\n        if (a > 0) { // trailing\n            M(a);\n        }\n    }\n}\n";
    check(
        source,
        &[],
        "class C\n{\n    void M(int a)\n    {\n        if (a > 0)\n        {\n            // trailing\n            M(a);\n        }\n    }\n}\n",
    );
    check(
        source,
        &["allow_comment_after_lbrace = true"],
        "class C\n{\n    void M(int a)\n    {\n        if (a > 0)\n        { // trailing\n            M(a);\n        }\n    }\n}\n",
    );
}

#[test]
fn column_zero_comments_stick_unless_asked() {
    let source = "class C\n{\n    void M(int a)\n    {\n        if (a > 0)\n        {\n        }\n\n// c\n        M(a);\n    }\n}\n";
    check(source, &[], source);
    check(
        source,
        &["stick_comment = false"],
        "class C\n{\n    void M(int a)\n    {\n        if (a > 0)\n        {\n        }\n\n        // c\n        M(a);\n    }\n}\n",
    );
}

#[test]
fn else_if_is_split_when_special_treatment_is_off() {
    let source = "class C\n{\n    void M(int a)\n    {\n        if (a > 0)\n        {\n        }\n        else if (a < 0)\n        {\n        }\n    }\n}\n";
    check(source, &[], source);
    check(
        source,
        &["special_else_if_treatment = false"],
        "class C\n{\n    void M(int a)\n    {\n        if (a > 0)\n        {\n        }\n        else\n            if (a < 0)\n            {\n            }\n    }\n}\n",
    );
}

#[test]
fn accessor_owner_and_case_block_braces() {
    let property = "class C\n{\n    int P\n    {\n        get { return 1; }\n    }\n}\n";
    check(
        property,
        &["accessor_owner_declaration_braces = end_of_line"],
        "class C\n{\n    int P {\n        get { return 1; }\n    }\n}\n",
    );
    let case = "class C\n{\n    void M(int a)\n    {\n        switch (a)\n        {\n            case 1:\n            {\n                M(a);\n                break;\n            }\n        }\n    }\n}\n";
    check(case, &[], case);
    check(
        case,
        &["case_block_braces = end_of_line"],
        "class C\n{\n    void M(int a)\n    {\n        switch (a)\n        {\n            case 1: {\n                M(a);\n                break;\n            }\n        }\n    }\n}\n",
    );
}
