class C1
{
    void M()
    {
        x = (a, b
                + c, d);
        x = (a + b
               + c, d);
        x = (a, b + c
                  + d, e);
        x = (a, b
                + c * (d
                       + e), f);
        x = (a, b
                + c, d
                     + e);
        x = (a, b
                + c, d, e
                        + f);
        x = (a
             + b, c, e
                     + f);
        x = (a,
            b
            + c, d);
        x = (a,
            b, c
               + d);
        x = (a, b
                + c
                * d, e);
        x = (a, Foo(1,
            2), c);
        x = (a, b, Foo(1,
            2));
        x = (a, b
            .C, d);
        x = (a, b && c
                  && d, d
                        && e);
        return (a, b
                   + c, d
                        + e);
        Foo((a, b
                + c, d
                     + e));
        Foo(a, b
               + c, d
                    + e);
        (int, int) x = (a, b
                           + c);
        x[0] = (a, b
                   + c, d
                        + e);
    }
}

class C2
{
    void M()
    {
        var content = await Task.Run<(A? B, C? D)
        >(() =>
        {
            a();
            b();
        }, ct);
        var content = await Task.Run<(A? B, C? D)>(() =>
        {
            a();
            b();
        }, ct);
        var content = await Task.Run<A>(() =>
        {
            a();
            b();
        }, ct);
        var content = Task.Run<(A B, C D)>(1,
            2);
    }
}