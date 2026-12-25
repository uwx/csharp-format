//! Granular ReSharper `space_*` behaviour, verified against the ReSharper CLI
//! (`Built-in: Reformat Code`, ReSharper 2026.2).

use std::path::Path;

use csformat_core::config::apply_key;
use csformat_core::{FormatOptions, format_source};

fn options(keys: &[(&str, bool)]) -> FormatOptions {
    let mut options = FormatOptions::default();
    options.insert_final_newline = false;
    let mut applied = Vec::new();
    for (key, value) in keys {
        apply_key(
            &mut options,
            &format!("resharper_csharp_space_{key}"),
            if *value { "true" } else { "false" },
            Path::new(".editorconfig"),
            &mut applied,
        );
    }
    options
}

fn format(source: &str, keys: &[(&str, bool)]) -> String {
    format_source(source, &options(keys)).output
}

#[test]
fn before_semicolon_applies_after_every_statement() {
    let source = "class C\n{\n    void M()\n    {\n        var z = 1;\n    }\n}";
    let expected = "class C\n{\n    void M()\n    {\n        var z = 1 ;\n    }\n}";
    assert_eq!(format(source, &[("before_semicolon", true)]), expected);
    assert_eq!(format(source, &[]), source);
}

#[test]
fn using_alias_equals_follows_around_alias_eq() {
    let source = "using Alias = System.Console;\nusing System;";
    let expected = "using Alias=System.Console ;\nusing System ;";
    assert_eq!(
        format(
            source,
            &[("around_alias_eq", false), ("before_semicolon", true)]
        ),
        expected
    );
}

#[test]
fn type_argument_and_parameter_angles() {
    let source = "class Box<T1, T2>\n{\n    List<int> items = new List<int>();\n}";
    let expected = "class Box < T1, T2 >\n{\n    List < int > items = new List < int >() ;\n}";
    assert_eq!(
        format(
            source,
            &[
                ("before_type_argument_angle", true),
                ("within_type_argument_angles", true),
                ("before_type_parameter_angle", true),
                ("within_type_parameter_angles", true),
                ("before_semicolon", true),
            ],
        ),
        expected
    );
}

#[test]
fn pointer_declaration_keeps_a_space_after_the_star() {
    let source = "class C\n{\n    int* pField;\n\n    unsafe void M()\n    {\n        int* p = null;\n    }\n}";
    let expected = "class C\n{\n    int * pField ;\n\n    unsafe void M()\n    {\n        int * p = null ;\n    }\n}";
    assert_eq!(
        format(
            source,
            &[
                ("before_pointer_asterik_declaration", true),
                ("before_semicolon", true),
            ],
        ),
        expected
    );
}

#[test]
fn generic_spacing_handles_adjacent_closers_and_unbound_types() {
    let source = "class C\n{\n    G<G<int> > spaced;\n    G<G<int>> compact;\n    System.Type Open => typeof(G<>);\n}";
    assert_eq!(format(source, &[]), source.replace("> >", ">>"));
    let expected = "class C\n{\n    G < G < int > > spaced;\n    G < G < int > > compact;\n    System.Type Open => typeof(G <>);\n}";
    assert_eq!(
        format(
            source,
            &[
                ("before_type_argument_angle", true),
                ("within_type_argument_angles", true)
            ]
        ),
        expected
    );
}

#[test]
fn array_rank_spacing_distinguishes_omitted_and_explicit_sizes() {
    let source = "class C\n{\n    G<int>[,] F() => new G<int>[2, 3];\n}";
    let expected = "class C\n{\n    G<int> [ , ] F() => new G<int>[ 2, 3 ];\n}";
    assert_eq!(
        format(
            source,
            &[
                ("before_array_rank_brackets", true),
                ("within_array_rank_brackets", true)
            ]
        ),
        expected
    );
}

#[test]
fn nullable_array_rank_uses_configured_spacing() {
    let source = "class C\n{\n    int? [] spaced;\n    int?[] compact;\n}";
    assert_eq!(format(source, &[]), source.replace("? [", "?["));
    assert_eq!(
        format(source, &[("before_array_rank_brackets", true)]),
        source.replace("?[]", "? []")
    );
}

#[test]
fn expression_parentheses_setting_only_applies_to_tuple_values() {
    let source = "class C\n{\n    (int, int) F() => ((int, int))(1, 2);\n    bool P(object x) => x is (1, 2);\n}";
    assert_eq!(
        format(source, &[("within_parentheses", true)]),
        source.replace("))(1, 2)", "))( 1, 2 )")
    );
}

#[test]
fn keyword_and_type_preference_glues_ref() {
    let source = "class C\n{\n    void M()\n    {\n        Take(ref (int, int) a);\n    }\n\n    void Take(ref (int, int) v) { }\n}";
    let expected = "class C\n{\n    void M()\n    {\n        Take(ref(int, int) a) ;\n    }\n\n    void Take(ref(int, int) v)\n    {\n    }\n}";
    assert_eq!(
        format(
            source,
            &[
                ("between_keyword_and_type", false),
                ("before_semicolon", true)
            ],
        ),
        expected
    );
}

#[test]
fn keyword_and_expression_preference_glues_return_and_throw() {
    let source = "class C\n{\n    (int, int) M()\n    {\n        throw (new Exception());\n        return (1, 2);\n    }\n}";
    let expected = "class C\n{\n    (int, int) M()\n    {\n        throw(new Exception()) ;\n        return(1, 2) ;\n    }\n}";
    assert_eq!(
        format(
            source,
            &[
                ("between_keyword_and_expression", false),
                ("before_semicolon", true),
            ],
        ),
        expected
    );
}

#[test]
fn lambda_arrow_spacing_is_separate_from_the_pointer_arrow() {
    let source = "class C\n{\n    void M()\n    {\n        Func<int, int> f = q => q + 1;\n        var s = ptr->ToString();\n    }\n}";
    let expected = "class C\n{\n    void M()\n    {\n        Func<int, int> f = q=>q + 1;\n        var s = ptr->ToString();\n    }\n}";
    assert_eq!(format(source, &[("around_lambda_arrow", false)]), expected);
}

#[test]
fn trailing_comment_space_and_attribute_gluing() {
    let source = "class C\n{\n    void M(int x)\n    {\n        var z = x; // trailing\n    }\n}";
    let expected = "class C\n{\n    void M(int x)\n    {\n        var z = x ;// trailing\n    }\n}";
    assert_eq!(
        format(
            source,
            &[
                ("before_trailing_comment", false),
                ("before_semicolon", true)
            ],
        ),
        expected
    );

    let attributes = "class C\n{\n    void M([NotNull] [ItemNotNull] string s)\n    {\n    }\n}";
    let expected = "class C\n{\n    void M([NotNull][ItemNotNull]string s)\n    {\n    }\n}";
    assert_eq!(
        format(
            attributes,
            &[
                ("after_attributes", false),
                ("between_attribute_sections", false),
            ],
        ),
        expected
    );
}

#[test]
fn unary_and_postfix_operator_spacing() {
    let source = "class C\n{\n    void M(int b)\n    {\n        int c = -b;\n        int d = !b;\n        int e = b++;\n    }\n}";
    let expected = "class C\n{\n    void M(int b)\n    {\n        int c = - b ;\n        int d = ! b ;\n        int e = b ++ ;\n    }\n}";
    assert_eq!(
        format(
            source,
            &[
                ("after_unary_minus_op", true),
                ("after_logical_not_op", true),
                ("near_postfix_and_prefix_op", true),
                ("before_semicolon", true),
            ],
        ),
        expected
    );
}

#[test]
fn constraint_colon_preferences() {
    let source = "class C\n{\n    void M<T1>() where T1 : IComparable<T1>\n    {\n    }\n}";
    assert_eq!(format(source, &[]), source);
    let expected = "class C\n{\n    void M<T1>() where T1:IComparable<T1>\n    {\n    }\n}";
    assert_eq!(
        format(
            source,
            &[
                ("before_type_parameter_constraint_colon", false),
                ("after_type_parameter_constraint_colon", false),
            ],
        ),
        expected
    );
}

#[test]
fn cast_is_glued_to_the_call_it_converts() {
    let source = "class C\n{\n    void M()\n    {\n        var r = (int, int)Method2();\n    }\n\n    (int, int) Method2()\n    {\n        return (1, 2);\n    }\n}";
    let expected = "class C\n{\n    void M()\n    {\n        var r = (int, int)Method2();\n    }\n\n    (int, int) Method2()\n    {\n        return (1, 2);\n    }\n}";
    assert_eq!(format(source, &[]), expected);
}

#[test]
fn empty_braces_and_accessors() {
    let source = "class C\n{\n    int P\n    {\n        get { }\n        set { }\n    }\n\n    int Auto { get; set; }\n}";
    assert_eq!(
        format(source, &[]),
        source,
        "`within_empty_braces` defaults on"
    );

    let expected = "class C\n{\n    int P\n    {\n        get {}\n        set {}\n    }\n\n    int Auto{get ;set ;}\n}";
    assert_eq!(
        format(
            source,
            &[
                ("within_empty_braces", false),
                ("before_singleline_accessorholder", false),
                ("in_singleline_accessorholder", false),
                ("between_accessors_in_singleline_property", false),
                ("before_semicolon", true),
            ],
        ),
        expected
    );
}

#[test]
fn slice_pattern_spacing() {
    let source = "class C\n{\n    void M(int[] a)\n    {\n        var t = a is [1, 2, .. var tail];\n    }\n}";
    assert_eq!(format(source, &[]), source);
    let expected = "class C\n{\n    void M(int[] a)\n    {\n        var t = a is [1, 2, ..var tail];\n    }\n}";
    assert_eq!(format(source, &[("within_slice_pattern", false)]), expected);
}

#[test]
fn spread_and_slice_preferences_only_apply_to_their_own_operands() {
    let source = "class C\n{\n    int[] F(int[] a) => [.. a[1 .. 2]];\n    bool P(int[] a) => a is [.. var tail];\n}";
    assert_eq!(
        format(source, &[("within_spread_pattern", false)]),
        source.replace(".. a[", "..a[")
    );
    assert_eq!(
        format(source, &[("within_slice_pattern", false)]),
        source.replace(".. var", "..var")
    );
}

#[test]
fn nested_unary_operators_respect_the_outer_operator_setting() {
    let source = "class C\n{\n    bool F(bool b) => !!(b);\n    int P(int x) => + ++x;\n}";
    assert_eq!(
        format(source, &[("after_unary_operator", true)]),
        source.replace("!!(b)", "! ! (b)")
    );
}

#[test]
fn slice_spacing_applies_to_parenthesized_and_relational_subpatterns() {
    let source = "class C\n{\n    bool P(int[] a) => a is [.. (1 or 2)];\n    bool Q(int[] a) => a is [.. < 1];\n}";
    assert_eq!(
        format(source, &[("within_slice_pattern", false)]),
        source.replace(".. ", "..")
    );
}

#[test]
fn parenthesis_spacing_uses_the_role_of_the_callee_or_keyword() {
    let source = include_str!("../../../fixtures/call_parentheses.cs");
    let expected = include_str!("../../../fixtures/expected/call_parentheses.configured.cs");
    let options = options(&[
        ("before_method_parentheses", true),
        ("before_empty_method_parentheses", true),
        ("before_method_call_parentheses", true),
        ("before_empty_method_call_parentheses", true),
        ("before_new_parentheses", true),
        ("before_if_parentheses", false),
        ("before_while_parentheses", false),
        ("before_typeof_parentheses", true),
        ("within_typeof_parentheses", true),
        ("before_sizeof_parentheses", true),
        ("within_sizeof_parentheses", true),
        ("before_default_parentheses", true),
        ("within_default_parentheses", true),
        ("before_checked_parentheses", true),
        ("within_checked_parentheses", true),
        ("before_nameof_parentheses", true),
        ("within_nameof_parentheses", true),
    ]);
    assert_eq!(format_source(source, &options).output, expected);
    assert_eq!(format_source(expected, &options).output, expected);
}

#[test]
fn nameof_and_new_parentheses() {
    let source = "class C\n{\n    void M()\n    {\n        var a = nameof(M);\n        List<int> x = new List<int>();\n    }\n}";
    let expected = "class C\n{\n    void M()\n    {\n        var a = nameof ( M );\n        List < int > x = new List < int >();\n    }\n}";
    assert_eq!(
        format(
            source,
            &[
                ("before_nameof_parentheses", true),
                ("within_nameof_parentheses", true),
                ("before_type_argument_angle", true),
                ("within_type_argument_angles", true),
            ],
        ),
        expected
    );
}

#[test]
fn typed_patterns_keep_the_gap_before_their_parentheses() {
    let source = "class C\n{\n    bool M(Point p) => p is Point(1, 2) or Point   (3, 4);\n    int N() => Call(1);\n}";
    let expected = "class C\n{\n    bool M(Point p) => p is Point(1, 2) or Point (3, 4);\n    int N() => Call (1);\n}";
    assert_eq!(
        format(source, &[("before_method_call_parentheses", true)]),
        expected
    );
}

#[test]
fn nested_slices_use_list_bracket_and_relational_pattern_spacing() {
    let source = "class C\n{\n    bool M(int[] xs) => xs is [_,..[>= -2 and < 1]] or [];\n}";
    let expected = "class C\n{\n    bool M(int[] xs) => xs is [ _, .. [ >=-2 and <1 ] ] or [ ];\n}";
    assert_eq!(
        format(
            source,
            &[
                ("within_list_pattern_brackets", true),
                ("around_relational_op", false)
            ]
        ),
        expected
    );
}

#[test]
fn tight_switch_arm_arrows_keep_generic_closers_separate() {
    let source = "class C\n{\n    int M(object v) => v switch { List<int> => -1, List<List<int>> => 2, _ => 0 };\n}";
    let expected = "class C\n{\n    int M(object v)=>v switch { List<int> =>-1, List<List<int>> =>2, _=>0 };\n}";
    let options = options(&[("around_lambda_arrow", false)]);
    assert_eq!(format_source(source, &options).output, expected);
    assert!(csformat_core::verify_source(source, &options).ok);
}

#[test]
fn roslyn_binary_spacing_leaves_arrows_to_their_own_setting() {
    let source = "class C\n{\n    bool E(int a,int b)=>(a+b)==(a-b);\n}";
    for (value, expression) in [("none", "(a+b)==(a-b)"), ("ignore", "(a + b) == (a - b)")] {
        let mut options = options(&[]);
        apply_key(
            &mut options,
            "csharp_space_around_binary_operators",
            value,
            Path::new(".editorconfig"),
            &mut Vec::new(),
        );
        let expected = format!("class C\n{{\n    bool E(int a, int b) => {expression};\n}}");
        assert_eq!(format_source(source, &options).output, expected);
    }
}

#[test]
fn recovered_control_following_a_keyword_keeps_the_header_space() {
    let source = "namespace N;\nclass C\n{\n    void M()\n    {\n        if (F(info.X) && seen.Add(info.X)) required.Add(new P());\n        if (F(info.X) && seen.Add(info.X)) required.Add(new P());\n    }\n}";
    let expected = "namespace N;\n\nclass C\n{\n    void M()\n    {\n        if (F(info.X) && seen.Add(info.X)) required.Add(new P());\n        if (F(info.X) && seen.Add(info.X)) required.Add(new P());\n    }\n}";
    assert_eq!(format(source, &[]), expected);
}

#[test]
fn generic_call_and_declaration_parentheses_use_their_own_setting() {
    let source = "namespace N;\nclass C\n{\n    extension<T>(List<T> list) { }\n    void M()\n    {\n        var n = P.Get<int>(1);\n        Func<T> F<T>(T x) => null;\n    }\n}";
    let expected = "namespace N;\n\nclass C\n{\n    extension<T> (List<T> list) { }\n\n    void M()\n    {\n        var n = P.Get<int> (1);\n        Func<T> F<T> (T x) => null;\n    }\n}";
    assert_eq!(
        format(
            source,
            &[
                ("before_method_call_parentheses", true),
                ("before_method_parentheses", true),
            ]
        ),
        expected
    );
}

#[test]
fn postfix_bang_keeps_the_authored_gap_before_switch_and_with() {
    let source = "class C\n{\n    int M(object v) => v! switch { _ => 1 };\n    C N(C c) => c! with { A = 1 };\n    int O(object v) => v!switch { _ => 1 };\n    C P(C c) => c!with { A = 1 };\n}";
    assert_eq!(format(source, &[]), source);
}
