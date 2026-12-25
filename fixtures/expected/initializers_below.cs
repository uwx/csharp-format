class C
{
    void M()
    {
        var x = new X(1,
                2)
            { A = 1 };
        var x = new X(1,
            2) { A = 1 };
        var x = new X(1,
            2)
        {
            A = 1
        };
        var x = new X(
                1, 2)
            { A = 1 };
        var x = new X(
                1, 2
            )
            { A = 1 };
        var x = new X(1, 2)
            { A = 1 };
        return new X(1,
                2)
            { A = 1 };
        Foo(new X(1,
                2)
            { A = 1 });
        Foo(3, new X(1,
                2)
            { A = 1 });
        Foo(3,
            new X(1,
                    2)
                { A = 1 });
        Foo(3,
            new X(1,
                    2)
                { A = 1 }, 4);
        Foo(3,
            new X(1,
                    new Y(2,
                            3)
                        { B = 1 })
                { A = 1 });
        Foo(3,
            new X(1,
                2)
            {
                A = 1
            });
        Foo(
            new X(1,
                    2)
                { A = 1 });
        x = new X(1,
                    2)
                { A = 1 }
            .B();
        x =
            new X(1,
                    2)
                { A = 1 };
        x = new List<int>(1,
                2)
            { 1, 2 };
        x = new X(new Y(1,
                2))
            { A = 1 };
        x = new X(q =>
            {
                a();
                b();
            })
            { A = 1 };
        x = b
            ? new X(1,
                    2)
                { A = 1 }
            : 2;
        x = q => new X(1,
                2)
            { A = 1 };
        Foo(new X(1, 2)
            { A = 1 }, 3);
        x = new X(1,
            2)
        {
            A = 1
        }.B;
    }
}