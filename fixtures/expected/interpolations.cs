class Interpolations
{
    string Text(int n) => $"{{literal}} {(n > 0 ? n + 1 : n - 1),-5:X2}";
    string Nested(int n) => $@"{$"value {n:D3}"}";
    string Raw(int n) => $$"""braces {{{n + 1}}} {{new { N = new { X = n } }.N.X}}""";

    string Multiline(int n) => $"{
        n + 1
    } {System.Math.Max(
        n, 2)}";

    string RawCall(int n) => $$"""
                               count {{System.Math.Max(
                                   n,
                                   2)}} done
                               """;

    string Format(int n) => $"{n,5:  #  'units'}";
    string Generic() => $"{typeof(System.Collections.Generic.List<System.Collections.Generic.List<int>>)}";
}