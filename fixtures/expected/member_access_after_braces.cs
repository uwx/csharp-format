class C1
{
    void M()
    {
        x = new X { A = 1 }
            .B;
        x = new X { A = 1 }
            .B();
        x = new X { A = 1 }
            .B.C()
            .D();
        x = new X { A = 1 }.B
            .C;
        x = new X() { A = 1 }
            .B;
        x = new[] { 1, 2 }
            .Length;
        x = new { A = 1 }
            .A;
        x = new X { A = 1 }
            ?.B;
        x = new X { A = 1 }
            [0];
        x = new X
            {
                A = 1
            }
            .B;
        x = new X
        {
            A = 1
        }.B;
        x = (y with { A = 1 })
            .B;
        x = z switch { 1 => 2, _ => 3 }
            .B;
        Foo(new X { A = 1 }
            .B, 2);
        x = new X { A = 1 }
            + 2;
        x = y is { A: 1 }
            && z;
    }
}

class C2
{
    void M()
    {
        var a = $"abc {new X { A = 1 }
            .B}";
        var b = $"abc {new X { A = 1 }
            .B()} {new[] { 1, 2 }
            .Length}";
        var c = $"abc {new X { A = 1 }
            .B
            .C()}";
        var d = $"{
            new X { A = 1 }
                .B
        }";
        var e = $"abc {F(1,
            2)} {new X { A = 1 }
            .B}";
        var f = $"abc {new X { A = 1 }
            ?.B}";
        var g = $"abc {new X { A = 1 }.B
            .C}";
        var h = $"abc {new X
            {
                A = 1
            }
            .B}";
    }
}

class C3
{
    void M()
    {
        x = new X
            {
                A = 1
            }
            .B
            .C();
        x = new X
            {
                A = 1
            }.B
            .C();
        x = new X
            {
                A = 1
            }.B()
            .C();
        var y = new X
            {
                A = 1
            }
            .B();
        return new X
            {
                A = new Y
                {
                    B = 1
                }
            }
            .B();
        Foo(new X
            {
                A = 1
            }
            .B(), 2);
        Foo(1, new[]
            {
                1
            }
            .B());
        new X
            {
                A = 1
            }
            .B();
        x = new X(1,
                2)
            {
                A = 1
            }
            .B();
        x = a switch
            {
                1 => 2
            }
            .B();
        x = new X
            {
                A = 1
            }
            ?.B;
        x = new X
            {
                A = 1
            }
            /* c */
            .B();
        x =
            new X
                {
                    A = 1
                }
                .B();
    }
}

class C4
{
    X a = new X
        {
            A = 1
        }
        .B();

    X P => new X
        {
            A = 1
        }
        .B();

    X c = new X { A = 1 }
        .B();

    X Q => new X { A = 1 }
        .B();
}