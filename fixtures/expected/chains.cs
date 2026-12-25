class C
{
    void M()
    {
        Foo(
            (await X())
            .GetProperty("error").GetString(),
            a.Single()
                .GetProperty("error").GetString(),
            new X()
                .GetProperty("error").GetString(),
            1
        );
        var x = (await X())
            .GetProperty("error").GetString();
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