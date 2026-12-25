class C1
{
    void M()
    {
        x = Foo(1,
                2) with
            {
                A = 1
            };
        x = Foo(1,
                2) with
            {
                A = 1
            };
        x = Foo(1,
                2)
            with
            {
                A = 1
            };
        x = Foo(1,
                2) with
            {
                A = 1
            };
        x = Foo(1,
                2) with
            {
                A = 1, B = 2
            };
        x = Foo(1,
                2) with
            {
            };
        x = Foo(1, 2) with { A = 1 };
        x = Foo(1, 2) with
        {
            A = 1
        };
        x = Foo(1, 2)
            with
            {
                A = 1
            };
        x = Foo(1, 2) with
        {
            A = 1
        };
        x = y with { A = 1 };
        x = y with
        {
            A = 1
        };
        x = y
                .Foo() with
            {
                A = 1
            };
        x = y.Foo()
                .Bar() with
            {
                A = 1
            };
        x = y.Foo()
                .Bar(1,
                    2) with
            {
                A = 1
            };
        x = y.Foo()
                .Bar() with
            {
                A = 1
            };
        x = (a
             + b) with
        {
            A = 1
        };
        x = new X(1,
                2) with
            {
                A = 1
            };
        x = new X
            {
                A = 1
            } with
            {
                A = 1
            };
        x = y[1,
                2] with
            {
                A = 1
            };
        x = Foo(q =>
            {
                a();
                b();
            }) with
            {
                A = 1
            };
        return Foo(1,
                2) with
            {
                A = 1
            };
        Foo(Bar(1,
                2) with
            {
                A = 1
            });
        Foo(3,
            Bar(1,
                    2) with
                {
                    A = 1
                });
        Foo(Bar(1,
                    2) with
                {
                    A = 1
                },
            3);
        x = q => Bar(1,
                2) with
            {
                A = 1
            };
        x = b && Bar(1,
                2) with
            {
                A = 1
            };
        x =
            Bar(1,
                    2) with
                {
                    A = 1
                };
        x = Foo(1,
                    2) with
                {
                    A = 1
                } with
            {
                B = 1
            };
        x = Foo(1,
                2) with
            {
                A = Bar(1,
                    2)
            };
        x = y with
        {
            A = Bar(1,
                2)
        };
        x = (Foo(1,
                2) with
            {
                A = 1
            }).B;
        x = Foo(1,
                2) with
            {
                A = 1
            } == c;
    }
}

class C2
{
    R P => Foo(1,
            2) with
        {
            A = 1
        };

    R f = Foo(1,
            2) with
        {
            A = 1
        };

    R g = Foo(1, 2) with { A = 1 };
}