//! Wrapping-style behaviour, verified against the ReSharper CLI
//! (`Built-in: Reformat Code`, ReSharper 2026.2).

use std::path::Path;

use csformat_core::config::{WrapStyle, apply_key};
use csformat_core::{FormatOptions, format_source};

fn options() -> FormatOptions {
    let mut options = FormatOptions::default();
    options.wrap.max_length = Some(120);
    options.insert_final_newline = true;
    options
}

fn format(source: &str, options: &FormatOptions) -> String {
    format_source(source, options).output
}

const CALL: &str = "class C
{
    void M()
    {
        CallMethod(argumentNumberOne, argumentNumberTwo, argumentNumberThree, argumentNumberFour, argumentNumberFive, argumentNumberSix);
    }
}
";

#[test]
fn chop_if_long_puts_each_argument_on_its_own_line() {
    let mut options = options();
    options.wrap.arguments = WrapStyle::ChopIfLong;
    let expected = "class C
{
    void M()
    {
        CallMethod(argumentNumberOne,
            argumentNumberTwo,
            argumentNumberThree,
            argumentNumberFour,
            argumentNumberFive,
            argumentNumberSix);
    }
}
";
    assert_eq!(format(CALL, &options), expected);
}

#[test]
fn closing_parenthesis_on_own_line_chops_multiple_arguments() {
    let mut options = options();
    options.wrap.arguments = WrapStyle::ChopIfLong;
    options.wrap.after_invocation_lpar = true;
    options.wrap.before_invocation_rpar = true;
    let source = "class C
{
    void M()
    {
        Select(state, IsArchive(selected) || items.Any(item => item.Id == selected)
            ? selected : \"\"
        );
    }
}
";
    let expected = "class C
{
    void M()
    {
        Select(
            state,
            IsArchive(selected) || items.Any(item => item.Id == selected)
                ? selected
                : \"\"
        );
    }
}
";
    assert_eq!(format(source, &options), expected);
    assert_eq!(format(expected, &options), expected);
}

#[test]
fn wrapped_single_constructor_argument_moves_after_opening_parenthesis() {
    let mut options = options();
    options.wrap.arguments = WrapStyle::ChopIfLong;
    options.wrap.after_invocation_lpar = true;
    options.wrap.before_invocation_rpar = true;
    let source = "class C
{
    object M() =>
        new($\"{name} has no registered formatter. Mark it [TightPackable], register one with \"
            + \"TightPackFormatterProvider.Register, or apply [TightPackCustomFormatter].\"
        );
}
";
    let expected = "class C
{
    object M() =>
        new(
            $\"{name} has no registered formatter. Mark it [TightPackable], register one with \"
            + \"TightPackFormatterProvider.Register, or apply [TightPackCustomFormatter].\"
        );
}
";
    assert_eq!(format(source, &options), expected);
    assert_eq!(format(expected, &options), expected);
}

#[test]
fn chop_always_chops_even_short_calls() {
    let mut options = options();
    options.wrap.arguments = WrapStyle::ChopAlways;
    let source = "class C
{
    void M()
    {
        CallMethod(a, b);
    }
}
";
    let expected = "class C
{
    void M()
    {
        CallMethod(a,
            b);
    }
}
";
    assert_eq!(format(source, &options), expected);
}

#[test]
fn wrap_if_long_fills_lines() {
    let mut options = options();
    options.wrap.arguments = WrapStyle::WrapIfLong;
    let expected = "class C
{
    void M()
    {
        CallMethod(argumentNumberOne, argumentNumberTwo, argumentNumberThree, argumentNumberFour, argumentNumberFive,
            argumentNumberSix);
    }
}
";
    assert_eq!(format(CALL, &options), expected);
}

#[test]
fn lpar_and_rpar_preferences_apply_to_chopped_calls() {
    let mut options = options();
    options.wrap.arguments = WrapStyle::ChopIfLong;
    options.wrap.after_invocation_lpar = true;
    options.wrap.before_invocation_rpar = true;
    let expected = "class C
{
    void M()
    {
        CallMethod(
            argumentNumberOne,
            argumentNumberTwo,
            argumentNumberThree,
            argumentNumberFour,
            argumentNumberFive,
            argumentNumberSix
        );
    }
}
";
    assert_eq!(format(CALL, &options), expected);
}

#[test]
fn wrap_before_comma_moves_separators_to_the_line_start() {
    let mut options = options();
    options.wrap.arguments = WrapStyle::ChopIfLong;
    options.wrap.before_comma = true;
    let expected = "class C
{
    void M()
    {
        CallMethod(argumentNumberOne
            , argumentNumberTwo
            , argumentNumberThree
            , argumentNumberFour
            , argumentNumberFive
            , argumentNumberSix);
    }
}
";
    assert_eq!(format(CALL, &options), expected);
}

#[test]
fn max_arguments_on_line_breaks_after_the_limit() {
    let mut options = options();
    options.wrap.max_arguments_on_line = Some(2);
    let source = "class C
{
    void M()
    {
        CallMethod(a, b, c, d, e);
    }
}
";
    let expected = "class C
{
    void M()
    {
        CallMethod(a, b,
            c, d,
            e);
    }
}
";
    assert_eq!(format(source, &options), expected);
}

#[test]
fn parameter_style_chops_declarations() {
    let mut options = options();
    options.wrap.parameters = WrapStyle::ChopAlways;
    let source = "class C
{
    void M(string x, C obj)
    {
    }
}
";
    let expected = "class C
{
    void M(string x,
        C obj)
    {
    }
}
";
    assert_eq!(format(source, &options), expected);
}

#[test]
fn enum_members_chop_always() {
    let mut options = options();
    options.wrap.enum_declaration = WrapStyle::ChopAlways;
    let source = "enum E { A, B, C }
";
    let expected = "enum E
{
    A,
    B,
    C
}
";
    assert_eq!(format(source, &options), expected);
}

#[test]
fn simple_list_patterns_stay_inline_even_with_chop_always() {
    let mut options = options();
    options.wrap.list_pattern = WrapStyle::ChopAlways;
    let source = "class C
{
    bool M(int[] arr) => arr is [1, 2, 3];
}
";
    let expected = "class C
{
    bool M(int[] arr) => arr is [1, 2, 3];
}
";
    assert_eq!(format(source, &options), expected);
}

#[test]
fn wrap_style_keys_are_resolved() {
    let mut options = FormatOptions::default();
    let mut applied = Vec::new();
    apply_key(
        &mut options,
        "resharper_csharp_wrap_arguments_style",
        "chop_if_long",
        Path::new(".editorconfig"),
        &mut applied,
    );
    apply_key(
        &mut options,
        "csharp_wrap_parameters_style",
        "chop_always",
        Path::new(".editorconfig"),
        &mut applied,
    );
    apply_key(
        &mut options,
        "resharper_csharp_max_invocation_arguments_on_line",
        "2",
        Path::new(".editorconfig"),
        &mut applied,
    );
    apply_key(
        &mut options,
        "resharper_csharp_wrap_chained_binary_expressions",
        "chop_if_long",
        Path::new(".editorconfig"),
        &mut applied,
    );
    assert_eq!(options.wrap.arguments, WrapStyle::ChopIfLong);
    assert_eq!(options.wrap.parameters, WrapStyle::ChopAlways);
    assert_eq!(
        options.wrap.chained_binary_expressions,
        WrapStyle::ChopIfLong
    );
    assert_eq!(options.wrap.max_arguments_on_line, Some(2));
    assert!(options.warnings.is_empty(), "{:?}", options.warnings);
}

#[test]
fn granular_space_overrides_match_resharper() {
    // Verified with the ReSharper CLI using the same .editorconfig keys.
    let mut options = FormatOptions::default();
    options.insert_final_newline = true;
    let mut applied = Vec::new();
    for (key, value) in [
        (
            "resharper_csharp_space_before_method_call_parentheses",
            "true",
        ),
        ("resharper_csharp_space_within_parentheses", "true"),
        ("resharper_csharp_space_within_if_parentheses", "true"),
        (
            "resharper_csharp_space_before_array_access_brackets",
            "true",
        ),
        ("resharper_csharp_space_before_method_parentheses", "true"),
    ] {
        apply_key(
            &mut options,
            key,
            value,
            Path::new(".editorconfig"),
            &mut applied,
        );
    }
    let source = "class C
{
    int M(int a)
    {
        if (a > 0)
        {
            return M(a) + a[0];
        }
        var z = (a + a) * 2;
        return z;
    }

    int M2(int b) => b;
}
";
    let expected = "class C
{
    int M (int a)
    {
        if ( a > 0 )
        {
            return M (a) + a [0];
        }

        var z = ( a + a ) * 2;
        return z;
    }

    int M2 (int b) => b;
}
";
    assert_eq!(format(source, &options), expected);
}

const BASE_LIST: &str = "namespace P
{
    public class Derived : Base, IFoo, IBar
    {
    }
}
";

#[test]
fn a_type_name_moves_down_when_its_header_does_not_fit() {
    let mut options = options();
    options.wrap.max_length = Some(30);
    let expected = "namespace P
{
    public class
        Derived : Base, IFoo,
        IBar
    {
    }
}
";
    assert_eq!(format(BASE_LIST, &options), expected);
}

#[test]
fn a_type_name_stays_up_when_its_first_base_entry_fits_nowhere() {
    let source = "namespace P
{
    public class DerivedLong : SomeVeryVeryLongBaseClassName123456789012345
    {
    }
}
";
    let mut options = options();
    options.wrap.max_length = Some(40);
    let expected = "namespace P
{
    public class DerivedLong :
        SomeVeryVeryLongBaseClassName123456789012345
    {
    }
}
";
    assert_eq!(format(source, &options), expected);
}

#[test]
fn a_long_type_name_breaks_after_the_keyword() {
    let source = "namespace P
{
    public class SomeVeryLongClassName1234
    {
    }
}
";
    let mut options = options();
    options.wrap.max_length = Some(40);
    let expected = "namespace P
{
    public class
        SomeVeryLongClassName1234
    {
    }
}
";
    assert_eq!(format(source, &options), expected);
}

#[test]
fn chop_always_breaks_after_the_colon_before_moving_the_type_name() {
    let mut options = options();
    options.wrap.max_length = Some(30);
    options.wrap.extends_list = WrapStyle::ChopAlways;
    let expected = "namespace P
{
    public class Derived :
        Base,
        IFoo,
        IBar
    {
    }
}
";
    assert_eq!(format(BASE_LIST, &options), expected);
}

#[test]
fn chop_if_long_chops_a_base_list_that_does_not_fit() {
    let mut options = options();
    options.wrap.max_length = Some(40);
    options.wrap.extends_list = WrapStyle::ChopIfLong;
    let expected = "namespace P
{
    public class Derived : Base,
        IFoo,
        IBar
    {
    }
}
";
    assert_eq!(format(BASE_LIST, &options), expected);
}

#[test]
fn chop_if_long_chops_the_entries_of_a_moved_base_colon() {
    let source = "namespace P
{
    public class Prim(int a) : Base(first), IFoo, IBar
    {
    }
}
";
    let mut options = options();
    options.wrap.max_length = Some(30);
    options.wrap.extends_list = WrapStyle::ChopIfLong;
    let expected = "namespace P
{
    public class Prim(int a)
        : Base(first),
            IFoo,
            IBar
    {
    }
}
";
    assert_eq!(format(source, &options), expected);
}

#[test]
fn force_chop_compound_conditions_break_every_operand() {
    let source = "class C\n{\n    void M(int a)\n    {\n        if (a > 0 && a < 10 && a != 5)\n        {\n            M(a);\n        }\n    }\n}\n";
    let mut options = options();
    assert_eq!(format(source, &options), source);
    options.wrap.force_chop_compound_if = true;
    let expected = "class C\n{\n    void M(int a)\n    {\n        if (a > 0 &&\n            a < 10 &&\n            a != 5)\n        {\n            M(a);\n        }\n    }\n}\n";
    assert_eq!(format(source, &options), expected);
}

#[test]
fn compound_chop_is_per_statement_and_aligns_with_the_condition() {
    let source = "class C
{
    void M(int a)
    {
        while (a > 0 && a < 10)
        {
            a--;
        }
        do
        {
            a++;
        }
        while (a > 0 && a < 10);
    }
}
";
    let mut while_options = options();
    while_options.wrap.force_chop_compound_while = true;
    let while_chopped = "class C
{
    void M(int a)
    {
        while (a > 0 &&
               a < 10)
        {
            a--;
        }

        do
        {
            a++;
        } while (a > 0 && a < 10);
    }
}
";
    assert_eq!(format(source, &while_options), while_chopped);

    let mut do_options = options();
    do_options.wrap.force_chop_compound_do = true;
    let do_chopped = "class C
{
    void M(int a)
    {
        while (a > 0 && a < 10)
        {
            a--;
        }

        do
        {
            a++;
        } while (a > 0 &&
                 a < 10);
    }
}
";
    assert_eq!(format(source, &do_options), do_chopped);
}

// A chopped parameter list breaks at its own commas only: the commas of a generic argument
// list inside a parameter are not separators (probe: `UI/Components/SettingsView.cs`).
#[test]
fn chopped_parameters_do_not_break_inside_generic_arguments() {
    let mut options = options();
    options.wrap.parameters = WrapStyle::ChopIfLong;
    let source = "class C
{
    private sealed class InputView(KeyboardNavigation navigation, Func<Key, bool> handleKey, Func<bool> capturing, Func<bool> previewActive, Func<UiState.RaceState?> menuHudPreview, Func<bool> hudPreviewActive) : View
    {
    }
}
";
    let expected = "class C
{
    private sealed class InputView(
        KeyboardNavigation navigation,
        Func<Key, bool> handleKey,
        Func<bool> capturing,
        Func<bool> previewActive,
        Func<UiState.RaceState?> menuHudPreview,
        Func<bool> hudPreviewActive) : View
    {
    }
}
";
    assert_eq!(format(source, &options), expected);
}

// A single lambda argument that spans lines does not make the enclosing call "chopped".
#[test]
fn a_lambda_body_break_does_not_chop_the_argument_list() {
    let mut options = options();
    options.wrap.arguments = WrapStyle::ChopIfLong;
    options.wrap.max_length = Some(130);
    let source = "class C
{
    void M()
    {
        var inside = hit.Any(target =>
            target.Id == 1 && target.Name == \"x\");
    }
}
";
    let expected = "class C
{
    void M()
    {
        var inside = hit.Any(target =>
            target.Id == 1 && target.Name == \"x\");
    }
}
";
    assert_eq!(format(source, &options), expected);
}

#[test]
fn multiline_nested_invocation_chops_outer_arguments() {
    let mut options = options();
    options.wrap.max_length = Some(130);
    options.wrap.arguments = WrapStyle::ChopIfLong;
    options.wrap.after_invocation_lpar = true;
    options.wrap.before_invocation_rpar = true;
    let source = "class C
{
    void M()
    {
        Array.Sort(indices, start, count, Comparer<int>.Create((a, b) =>
            {
                return a.CompareTo(b);
            }
        )
        );
    }
}
";
    let expected = "class C
{
    void M()
    {
        Array.Sort(
            indices,
            start,
            count,
            Comparer<int>.Create((a, b) => { return a.CompareTo(b); }
            )
        );
    }
}
";
    assert_eq!(format(source, &options), expected);
    assert_eq!(format(expected, &options), expected);
}

#[test]
fn nested_invocation_reindents_existing_argument_lines() {
    let mut options = options();
    options.wrap.arguments = WrapStyle::ChopIfLong;
    options.wrap.after_invocation_lpar = true;
    options.wrap.before_invocation_rpar = true;
    let source = "class C
{
    unsafe void M()
    {
        Check(context->Map(
            (Resource*)buffer,
            0,
            &mapped
        ), \"message\"
        );
    }
}
";
    let expected = "class C
{
    unsafe void M()
    {
        Check(
            context->Map(
                (Resource*)buffer,
                0,
                &mapped
            ),
            \"message\"
        );
    }
}
";
    assert_eq!(format(source, &options), expected);
    assert_eq!(format(expected, &options), expected);
}

#[test]
fn multiline_call_in_single_tuple_argument_reindents() {
    let mut options = options();
    options.wrap.arguments = WrapStyle::ChopIfLong;
    options.wrap.after_invocation_lpar = true;
    options.wrap.before_invocation_rpar = true;
    let source = "class C
{
    void M()
    {
        surfaces.Add((height, new Polygon(
            vertices,
            color
        ))
        );
    }
}
";
    let expected = "class C
{
    void M()
    {
        surfaces.Add(
            (height, new Polygon(
                vertices,
                color
            ))
        );
    }
}
";
    assert_eq!(format(source, &options), expected);
    assert_eq!(format(expected, &options), expected);
}

#[test]
fn collection_argument_reindents_elements_and_closer() {
    let mut options = options();
    options.wrap.arguments = WrapStyle::ChopIfLong;
    options.wrap.after_invocation_lpar = true;
    options.wrap.before_invocation_rpar = true;
    let source = "class C
{
    void M()
    {
        if (solo)
        {
            Work();
        }
        else
            racers.AddRange(
                [
                new Racer(1),
                new Racer(2)
            ]
            );
    }
}
";
    let expected = "class C
{
    void M()
    {
        if (solo)
        {
            Work();
        }
        else
            racers.AddRange(
                [
                    new Racer(1),
                    new Racer(2)
                ]
            );
    }
}
";
    assert_eq!(format(source, &options), expected);
    assert_eq!(format(expected, &options), expected);
}

#[test]
fn short_nested_invocation_does_not_chop_outer_arguments() {
    let mut options = options();
    options.wrap.arguments = WrapStyle::ChopIfLong;
    options.wrap.after_invocation_lpar = true;
    options.wrap.before_invocation_rpar = true;
    let source = "class C
{
    void M()
    {
        Array.Sort(indices, Comparer<int>.Create((a, b) => a.CompareTo(b)));
    }
}
";
    assert_eq!(format(source, &options), source);
}

#[test]
fn multiline_constructor_in_fluent_lambda_indents_its_arguments() {
    let mut options = options();
    options.wrap.arguments = WrapStyle::ChopIfLong;
    options.wrap.after_invocation_lpar = true;
    options.wrap.before_invocation_rpar = true;
    let source = "class C
{
    object M() => items
        .Select(item => new StageOption(
            item.Name,
            item.Author
        )
        )
        .ToArray();
}
";
    let expected = "class C
{
    object M() => items
        .Select(item => new StageOption(
                item.Name,
                item.Author
            )
        )
        .ToArray();
}
";
    assert_eq!(format(source, &options), expected);
    assert_eq!(format(expected, &options), expected);
}

#[test]
fn long_binary_chain_chops_at_every_operator() {
    let mut options = options();
    options.wrap.max_length = Some(60);
    options.wrap.chained_binary_expressions = WrapStyle::ChopIfLong;
    options.wrap.before_binary_opsign = true;
    let source = "class C
{
    bool Test() => firstValue && secondValue && thirdValue && fourthValue && fifthValue;
}
";
    let expected = "class C
{
    bool Test() => firstValue
                   && secondValue
                   && thirdValue
                   && fourthValue
                   && fifthValue;
}
";
    assert_eq!(format(source, &options), expected);
    assert_eq!(format(expected, &options), expected);
}

#[test]
fn multiline_binary_chain_chops_at_every_operator() {
    let mut options = options();
    options.wrap.chained_binary_expressions = WrapStyle::ChopIfLong;
    options.wrap.before_binary_opsign = true;
    let source = "class C
{
    bool M(int a, int b, int c, int d) => a > b && b < c
        && c < d;
}
";
    let expected = "class C
{
    bool M(int a, int b, int c, int d) => a > b
                                          && b < c
                                          && c < d;
}
";
    assert_eq!(format(source, &options), expected);
    assert_eq!(format(expected, &options), expected);
}

#[test]
fn leading_binary_operator_stays_with_operand() {
    let mut options = options();
    options.wrap.chained_binary_expressions = WrapStyle::ChopIfLong;
    options.wrap.before_binary_opsign = true;
    let source = "class C
{
    void M()
    {
        if (maxX < centerX - half
            || minX > centerX + half
            ||
            maxY < centerY - half
            || minY > centerY + half)
            continue;
    }
}
";
    let expected = "class C
{
    void M()
    {
        if (maxX < centerX - half
            || minX > centerX + half
            || maxY < centerY - half
            || minY > centerY + half)
            continue;
    }
}
";
    assert_eq!(format(source, &options), expected);
    assert_eq!(format(expected, &options), expected);
}

#[test]
fn short_binary_chain_stays_inline() {
    let mut options = options();
    options.wrap.chained_binary_expressions = WrapStyle::ChopIfLong;
    let source = "class C
{
    bool M(bool a, bool b, bool c) => a && b && c;
}
";
    assert_eq!(format(source, &options), source);
}

#[test]
fn multiline_lambda_chops_outer_arguments() {
    let mut options = options();
    options.wrap.arguments = WrapStyle::ChopIfLong;
    options.wrap.after_invocation_lpar = true;
    options.wrap.before_invocation_rpar = true;
    let source = "class C
{
    void M()
    {
        Other(1, 2, () =>
        {
            Work();
            Work();
        });
    }
}
";
    let expected = "class C
{
    void M()
    {
        Other(
            1,
            2,
            () =>
            {
                Work();
                Work();
            }
        );
    }
}
";
    assert_eq!(format(source, &options), expected);
    assert_eq!(format(expected, &options), expected);
}

// With a single argument there is no comma to chop at, so a long call is left long
// (probe: `new ColorRamp(colors.Select(...).ToArray())` in NFM-World).
#[test]
fn a_long_call_with_one_argument_is_not_chopped() {
    let mut options = options();
    options.wrap.arguments = WrapStyle::ChopIfLong;
    options.wrap.max_length = Some(130);
    let source = "class C
{
    void M()
    {
        var ramp = new ColorRamp(colors.Select((c, i) => (colorPos?[i] ?? (float)i / (colors.Length - 1), c)).ToArray());
    }
}
";
    let expected = "class C
{
    void M()
    {
        var ramp = new ColorRamp(colors.Select((c, i) => (colorPos?[i] ?? (float)i / (colors.Length - 1), c)).ToArray());
    }
}
";
    assert_eq!(format(source, &options), expected);
}

// An initializer that does not fit is filled, and the elements stay at the brace indent.
#[test]
fn a_long_initializer_fills_and_keeps_the_element_indent() {
    let mut options = options();
    options.wrap.max_length = Some(130);
    let mut elements = Vec::new();
    for n in 1..=40 {
        elements.push(format!("\"e{n}\""));
    }
    let source = format!(
        "class C
{{
    void M()
    {{
        var names = new HashSet<string>(StringComparer.Ordinal)
        {{
            {}
        }};
    }}
}}
",
        elements.join(", ")
    );
    // ReSharper fills 18 / 16 / 6 elements per line at 130 columns.
    let line = |range: std::ops::Range<usize>| elements[range].join(", ");
    let expected = format!(
        "class C
{{
    void M()
    {{
        var names = new HashSet<string>(StringComparer.Ordinal)
        {{
            {},
            {},
            {}
        }};
    }}
}}
",
        line(0..18),
        line(18..34),
        line(34..40)
    );
    assert_eq!(format(&source, &options), expected);
}

// `max_initializer_elements_on_line` only applies while the initializer is re-flowed
// (`keep_existing_initializer_arrangement = false`); ReSharper keeps the author's grouping
// with the default `keep_existing_*` setting.
#[test]
fn the_initializer_element_limit_only_applies_when_reflowing() {
    let mut kept = options();
    kept.wrap.max_length = Some(130);
    kept.wrap.max_initializer_elements_on_line = Some(1);
    let mut reflowed = kept.clone();
    reflowed.keep.initializer_arrangement = false;
    let source = "class C
{
    void M()
    {
        var values = new Foo
        {
            A = 0, B = 1, C = 2, D = 3, E = 4, F = 5, A = 6, B = 7, C = 8, D = 9, E = 10, F = 11, A = 12, B = 13
        };
    }
}
";
    assert_eq!(format(source, &kept), source);
    let expected = "class C
{
    void M()
    {
        var values = new Foo
        {
            A = 0,
            B = 1,
            C = 2,
            D = 3,
            E = 4,
            F = 5,
            A = 6,
            B = 7,
            C = 8,
            D = 9,
            E = 10,
            F = 11,
            A = 12,
            B = 13
        };
    }
}
";
    assert_eq!(format(source, &reflowed), expected);
}

// A call chain in the true branch of a conditional indents past the `?` line.
#[test]
fn a_ternary_true_branch_chain_indents_under_the_question_mark() {
    let mut options = options();
    options.wrap.max_length = Some(130);
    options.wrap.chained_method_calls = true;
    let source = "class C
{
    void M()
    {
        console.RegisterArgumentAutocompleter(
            \"create\",
            (args, position) =>
                position == 0
                    ? BackendGameSparker.stage_parts.Select(part => part.FileName)
                        .Concat(BackendGameSparker.vendor_stage_parts.Select(part => part.FileName))
                        .ToArray()
                    : []
        );
    }
}
";
    assert_eq!(format(source, &options), source);
}

/// Options of a project that chops long constructs and gives parentheses their own lines.
fn chopping_options() -> FormatOptions {
    let mut options = options();
    options.wrap.max_length = Some(130);
    options.wrap.arguments = WrapStyle::ChopIfLong;
    options.wrap.parameters = WrapStyle::ChopIfLong;
    options.wrap.chained_binary_expressions = WrapStyle::ChopIfLong;
    options.wrap.before_binary_opsign = true;
    options.wrap.after_invocation_lpar = true;
    options.wrap.before_invocation_rpar = true;
    options.wrap.after_declaration_lpar = true;
    options.wrap.before_declaration_rpar = true;
    options.wrap.before_arrow_with_expressions = true;
    options.keep.embedded_arrangement = false;
    options
}

#[test]
fn lone_lambda_stays_next_to_the_parenthesis() {
    let options = chopping_options();
    let source = "class C
{
    void M()
    {
        Foo(
            () => client.Load(1)
        );
        Assert.ThrowsExactly<InvalidDataException>(() => RadpackSerializer.Deserialize(bytes, maxCompressedBytes: 16, RadpackLimits.MaxDecompressedBytes));
        await Assert.ThrowsExactlyAsync<FileNotFoundException>(() => RadpackSerializer.Deserialize(bytesssssssssssssssssssssssssssssss, MaxDecompressed));
    }
}
";
    let expected = "class C
{
    void M()
    {
        Foo(() => client.Load(1)
        );
        Assert.ThrowsExactly<InvalidDataException>(() => RadpackSerializer.Deserialize(
                bytes,
                maxCompressedBytes: 16,
                RadpackLimits.MaxDecompressedBytes
            )
        );
        await Assert.ThrowsExactlyAsync<FileNotFoundException>(()
            => RadpackSerializer.Deserialize(bytesssssssssssssssssssssssssssssss, MaxDecompressed)
        );
    }
}
";
    assert_eq!(format(source, &options), expected);
    assert_eq!(format(expected, &options), expected);
}

#[test]
fn values_move_below_the_operator_when_they_fit_there() {
    let options = chopping_options();
    let source = "class C
{
    void M()
    {
        trivia = elastic ? SyntaxFactory.ElasticCarriageReturnLineFeeeeeeeeeeeed : SyntaxFactory.CarriageReturnLineFeeeeeeeeeeeed;
        var aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa = bbbbbbbbbbbbbbbbbbbbbbbbbbbbbb ? ccccccccccccccccccccccccccccccccccccc : dddd;
        var typeName = tree.GetCompilationUnitRoot().DescendantNodes().Where(n => n.IsKind(SyntaxKind.GenericNamexxxxxxxxxxxxxxxxxx)).Single();
        Foo(e => { a(); b(); });
        Foo(e => { if (x) y(); });
        Foo(e => { a(); });
        Foo(e => { var x = 1; });
        var q = e => { a(); b(); };
    }
}
";
    let expected = "class C
{
    void M()
    {
        trivia = elastic ? SyntaxFactory.ElasticCarriageReturnLineFeeeeeeeeeeeed : SyntaxFactory.CarriageReturnLineFeeeeeeeeeeeed;
        var aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa =
            bbbbbbbbbbbbbbbbbbbbbbbbbbbbbb ? ccccccccccccccccccccccccccccccccccccc : dddd;
        var typeName = tree.GetCompilationUnitRoot().DescendantNodes()
            .Where(n => n.IsKind(SyntaxKind.GenericNamexxxxxxxxxxxxxxxxxx)).Single();
        Foo(e =>
            {
                a();
                b();
            }
        );
        Foo(e =>
            {
                if (x) y();
            }
        );
        Foo(e => { a(); });
        Foo(e =>
            {
                var x = 1;
            }
        );
        var q = e =>
        {
            a();
            b();
        };
    }
}
";
    assert_eq!(format(source, &options), expected);
    assert_eq!(format(expected, &options), expected);
}

#[test]
fn chains_and_calls_are_indented_from_their_own_line() {
    let options = chopping_options();
    let source = "class C
{
    void M()
    {
        Foo(
            (await X())
                .GetProperty(\"error\").GetString(),
            a.Single()
            .GetProperty(\"error\").GetString(),
            new X()
            .GetProperty(\"error\").GetString(),
            1
        );
        var x = (await X())
        .GetProperty(\"error\").GetString();
        foreach (var a in (b)
            .Foo().Bar())
            X();
        var a4 = Foo(
            1,
            2
        )
        .Bar();
        d = c
        with { A = 1,
            B = 2 };
        x = new Foo
        { A = 1 };
        for (var i = 0; i < 1
            && x; i++) { }
    }
}
";
    let expected = "class C
{
    void M()
    {
        Foo(
            (await X())
            .GetProperty(\"error\").GetString(),
            a.Single()
                .GetProperty(\"error\").GetString(),
            new X()
                .GetProperty(\"error\").GetString(),
            1
        );
        var x = (await X())
            .GetProperty(\"error\").GetString();
        foreach (var a in (b)
                 .Foo().Bar())
            X();
        var a4 = Foo(
                1,
                2
            )
            .Bar();
        d = c
            with
            {
                A = 1,
                B = 2
            };
        x = new Foo
            { A = 1 };
        for (var i = 0;
             i < 1
             && x;
             i++)
        {
        }
    }
}
";
    assert_eq!(format(source, &options), expected);
    assert_eq!(format(expected, &options), expected);
}

#[test]
fn long_expression_body_moves_below_the_declaration() {
    let options = chopping_options();
    let source = "class C
{
    private static int Foooooooooooooooooooooooooooooooooooooooo(int aaaaaaaaaaaaa, int bbbbbbbbbbbbbbbbbbb) => Barrrrrrrrrrr(aaaaaaaaaaaaaaa, 2);
}
";
    let expected = "class C
{
    private static int Foooooooooooooooooooooooooooooooooooooooo(int aaaaaaaaaaaaa, int bbbbbbbbbbbbbbbbbbb)
        => Barrrrrrrrrrr(aaaaaaaaaaaaaaa, 2);
}
";
    assert_eq!(format(source, &options), expected);
    assert_eq!(format(expected, &options), expected);
}

#[test]
fn switch_statements_expand_without_kept_arrangement() {
    let options = chopping_options();
    let source = "class C
{
    void M()
    {
        switch (x)
        {
            case 0: A = 1; break;
            case 1: return;
        }
    }
}
";
    let expected = "class C
{
    void M()
    {
        switch (x)
        {
            case 0:
                A = 1;
                break;
            case 1:
                return;
        }
    }
}
";
    assert_eq!(format(source, &options), expected);
    assert_eq!(format(expected, &options), expected);
}

#[test]
fn chopped_operators_join_a_break_behind_them() {
    let mut options = options();
    options.wrap.chained_binary_expressions = WrapStyle::ChopIfLong;
    options.wrap.before_binary_opsign = true;
    let source = "class C
{
    void M()
    {
        var x = a && b ||
            c;
        var y = a || b && c
            || d;
    }
}
";
    let expected = "class C
{
    void M()
    {
        var x = a && b || c;
        var y = a
                || b && c
                || d;
    }
}
";
    assert_eq!(format(source, &options), expected);
    assert_eq!(format(expected, &options), expected);
}

#[test]
fn overlong_calls_and_patterns_break_like_resharper() {
    let mut options = options();
    options.wrap.max_length = Some(130);
    options.wrap.arguments = WrapStyle::ChopIfLong;
    options.wrap.chained_binary_expressions = WrapStyle::ChopIfLong;
    options.wrap.before_binary_opsign = true;
    options.wrap.after_invocation_lpar = true;
    options.wrap.before_invocation_rpar = true;
    options.wrap.before_arrow_with_expressions = true;
    let source = "class C
{
    void M()
    {
        x = Foo.Bbbbbbbb.Where(zz => zz.Aaaaaaaa == Bbbbbbb.Ccccccc && !zz.xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx);
        x = Foo.Bbbbbbbb.Where(zz => zz.Aaaaaaaa == Bbbbbbb.Ccccccc && !zz.xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx);
        x = Foo.Bbbbbbbb.Where(zz => zz.Aaaaaaaa == Bbbbbbb.Ccccccc && !zz.xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx);
        mmmmmm.Shooow(\"Update required\", \"xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx\", _ => callbacks++);
        mmmmmm.Shooow(\"Update required\", \"xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx\", _ => callbacks++);
        x = aaaaaaaaaaaaaaaaaaaa.Bbbbbbbbbbbbbbb(1) is { Ccccccccccccc: true, Ddddddddddddddd: 12345, Eeeeeeeeeeeeeeeee: { Ffffffffffff: 1 } };
        var a = await Task.Run<(A? B, C? D)>(() =>
        {
            a();
            b();
        }, ct);
    }
}
";
    let expected = "class C
{
    void M()
    {
        x = Foo.Bbbbbbbb.Where(zz => zz.Aaaaaaaa == Bbbbbbb.Ccccccc && !zz.xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx);
        x = Foo.Bbbbbbbb.Where(zz => zz.Aaaaaaaa == Bbbbbbb.Ccccccc && !zz.xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx
        );
        x = Foo.Bbbbbbbb.Where(zz
            => zz.Aaaaaaaa == Bbbbbbb.Ccccccc && !zz.xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx
        );
        mmmmmm.Shooow(\"Update required\", \"xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx\", _ => callbacks++);
        mmmmmm.Shooow(
            \"Update required\",
            \"xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx\",
            _ => callbacks++
        );
        x = aaaaaaaaaaaaaaaaaaaa.Bbbbbbbbbbbbbbb(1) is
            { Ccccccccccccc: true, Ddddddddddddddd: 12345, Eeeeeeeeeeeeeeeee: { Ffffffffffff: 1 } };
        var a = await Task.Run<(A? B, C? D)>(
            () =>
            {
                a();
                b();
            },
            ct
        );
    }
}
";
    assert_eq!(format(source, &options), expected);
    assert_eq!(format(expected, &options), expected);
}

#[test]
fn query_wrap_style_controls_clause_and_into_breaks() {
    let source = "class C\n{\n    object M() => from x in xs group x by x into g select g;\n}\n";
    let mut options = options();
    let mut applied = Vec::new();
    for (key, value) in [
        ("resharper_csharp_wrap_linq_expressions", "chop_always"),
        ("resharper_csharp_wrap_before_linq_expression", "true"),
        ("resharper_csharp_place_linq_into_on_new_line", "false"),
    ] {
        apply_key(
            &mut options,
            key,
            value,
            Path::new(".editorconfig"),
            &mut applied,
        );
    }
    assert_eq!(
        format(source, &options),
        "class C\n{\n    object M() =>\n        from x in xs\n        group x by x into g\n        select g;\n}\n"
    );
}

#[test]
fn query_wrap_if_long_fills_each_line_with_clauses() {
    let mut options = options();
    options.wrap.max_length = Some(50);
    options.wrap.linq_expressions = Some(WrapStyle::WrapIfLong);
    let source =
        "class B\n{\n    object D() => Call(from x in xs where x > 0 where x < 10 select x);\n}\n";
    let expected = "class B\n{\n    object D() => Call(from x in xs where x > 0\n        where x < 10 select x);\n}\n";
    assert_eq!(format(source, &options), expected);
}

#[test]
fn reflowing_a_query_removes_member_spacing_created_by_clause_breaks() {
    let mut options = options();
    apply_key(
        &mut options,
        "resharper_csharp_keep_user_linebreaks",
        "false",
        Path::new(".editorconfig"),
        &mut Vec::new(),
    );
    let source = "class Q\n{\n    int[] a;\n    object M() => from x in a\n where x > 0\n select x;\n    int Next() => 1;\n}\n";
    let expected = "class Q\n{\n    int[] a;\n    object M() => from x in a where x > 0 select x;\n    int Next() => 1;\n}\n";
    assert_eq!(format(source, &options), expected);
}

#[test]
fn aligned_queries_use_spaces_after_structural_tabs() {
    let mut options = options();
    options.indent_style = csformat_core::config::IndentStyle::Tab;
    options.align.linq_query = true;
    let source = "class Q\n{\n    object Join() => from x in a\n join y in b\n on x\n equals y\n select y;\n}\n";
    let expected = "class Q\n{\n\tobject Join() => from x in a\n\t                 join y in b\n\t\t                 on x\n\t\t                 equals y\n\t                 select y;\n}\n";
    assert_eq!(format(source, &options), expected);
}
