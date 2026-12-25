class C
{
    void M()
    {
        var a = $"{i + 1} {i + 1} {i} {i}{i}";
        var b = $"{x,5} {x,5} {x,-5:N2} {x: N2} {x:N2 } {x,5:  X}";
        var c = $"{Foo(a, b)} {Foo(a, b)} {(a ? b : c)} {(a ? b : c)} {a[1]} {(int)x} {(int)x}";
        var d = $"{Foo($"{i + 1} {j}")} {new X { A = 1 }} {new X { A = 1 }.A} {list.Select(x => x + 1)}";
        var e = $@"{i + 1}
  {i + 2}";
        var f = $"""
                 {i + 1} {j,5:N2 }
                   {Foo(a, b)}
                 """;
        var g = $$"""{{i + 1}} {i+1} {{j}}""";
        var h = $"{{i+1}} {{{i + 1}}} {{ {i + 1} }}";
        var k = $"{a switch { 1 => 2, _ => 3 }} {x is { A: 1 }} {-i} {-i} {!b} {a ?? b} {a.b.c} {a?.b} {i++}";
        var m = $"{(x: 1, y: 2)}";
        var n = $"{x:yyyy-MM-dd  HH:mm} {x = 1} {global::A.B} {await X()} {typeof(int)} {nameof(a)} {a < b} {(a < b)}";
        var o = $"{(x) => { return 1; }}";
        $"{i + 1}".Foo(1, 2);
        Foo($"{i + 1}", $@"{i + 1}");
    }
}