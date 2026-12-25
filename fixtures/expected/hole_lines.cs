class C
{
    void M()
    {
        var e = $@"{
            i + 3
        }";
        var e2 = $@"xxxxxxxxxxxx{
            i + 3}yyy {
                j}";
        var e3 = $"{
            i + 3
              + 4
        } tail";
        var e4 = $"abc {a
                        + b}";
        var e5 = $"abc {a +
                        b}";
        var e6 = $"abc {F(a,
            b,
            c
        )} {G(
        a, b)}";
        F(1, $"abc {a
                    + b}", 2);
        var e7 = $"abc {x
            .Foo()
            .Bar()}";
        var e8 = $"abc {(a
            ? b
            : c)}";
        var e9 = $"abc {a switch
        {
            1 => 2,
            _ => 3
        }}";
        var e10 = $"abc {list.Select(x =>
        {
            return x + 1;
        })}";
        var e11 = $"abc {new X
        {
            A = 1,
            B = 2
        }}";
        var e12 = $"abc {a
            ,5}";
        var e13 = $"abc {a
            :N2}";
        var a = $"abc {F(
            a, b)} {G(
            c)}";
        var b = $"abc {a /* c */
                       + b // d
                       + c}";
        var c = $"abc {
// lead
            a + b
// tail
        }";
        var d = $"abc {a[
            1]} {new[]
        {
            1,
            2
        }} {(a,
        b)} {x is
        Foo}";
        var e = $"abc {a.B.C(x)
            .D()
            .E(1,
                2)}";
        var f = $"abc {(a
                        + b)}";
        var g = $"abc {F(a
                         + b)}";
        var h = $"abc {!a
            && b || c
            && d}";
        var i = $"abc {a ??
                       b} {await
                       x} {from x in y
                       where x
                       select x}";
        var j = $"abc {a =>
            b}";
        var k = $"abc {list.Select(x => { a(); return x; })
            .Foo()}";
        var l = $"abc {x
            .Foo()
        }";
    }
}