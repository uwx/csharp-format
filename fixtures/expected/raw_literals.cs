using System;

class RawLiterals
{
    static string Text() => """
                            alpha
                              beta	value

                            omega
                            """;

    static ReadOnlySpan<byte> Bytes() => """"
                                         """quoted"""
                                         """"U8;

    static string Braces(int n) => $$"""value {{{n}}} and {{new { N = n }.N}}""";

    static string Verbatim(int n) => $$"""
                                       {{@"left
        right"}}: {{n:X2}}
                                       """;

    static int Tail() => 1 + 2;
}