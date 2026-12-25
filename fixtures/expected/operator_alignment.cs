class C1
{
    void M()
    {
        var xyz = b && d
                    && c;
        var xyz = b && d && e
                  && c && f
                  && g;
        var xyz = b
                  && d && c;
        var xyz = b && d ||
                  c;
        var xyz = b && d &&
                  c;
        var xyz = b || d && e
                         && c;
        var xyz = b || d && e
                    || c;
        var xyz = b || d
            && e || c;
        var xyz = b + d * e
                    + c;
        var xyz = b + d
            * e + c;
        var xyz = b == d
                  && c;
        var xyz = b == d && e
            == f;
        var xyz = b && (d
                        || e);
        var xyz = (b && d
                     && e);
        var xyz = !(b && d
                      && e) && f
                            && g;
        return b && d
                 && c;
        return b && d &&
               c;
        if (b && d
              && c) a();
        while (b && d
                 && c) a();
        Foo(b && d
              && c);
        Foo(1, b && d
                 && c, 2);
        Foo(1,
            b && d
              && c, 2);
        x = b && d
              && c;
        x = q => b && d
                   && c;
        x = b ?? d
            ?? c;
        x = b && d
            ? 1
            : 2;
        x = b
            ? c && d
                && e
            : 2;
        x = "a" + b
                + "c" + d
                + "e";
        x = b is C && d
                   && c;
        x = b && d
              && Foo(1,
                  2);
        x = b && d
              && c.D()
                  .E();
        x =
            b && d
              && c;
        x = b && d // c
              && c;
        x = Foo(1,
                2) && d
                   && c;
        x += b + d
               + c;
        await b(c + d
                  + e);
        var y = new X
        {
            A = b && d
                  && c
        };
        var y = new X
        {
            A = b && d
                  && c
        };
    }
}

class C2
{
    bool P => a && b
                && c;

    bool M() => a && b
                  && c;

    bool f = a && b
               && c;

    bool g = a &&
             b;

    int h = a + b +
            c;
}

class C3
{
    void M()
    {
        var xyz = b && d && Foo(1,
                      2)
                  && c;
        var xyz = b && d
                    && c && e;
        var xyz = b || d && e && f
            && g;
        var xyz = b || d && e
                         && g
                    || h;
        var xyz = b || d && e
                    || g && h
                         && i;
        var xyz = b && d || e
                         || g;
        var xyz = b && d
                    && e || g;
        var xyz = b && d
                    && e
                  || g;
        var xyz = b && d
                  || g;
        var xyz = b && d.X
                        .Y()
                    && g;
        var xyz = b.C(1)
                .D() && d
                     && g;
        var xyz = Foo(1,
                2) && d
                   && g;
        var xyz = b == 1 && d == 2
                         && g == 3;
        var xyz = b == 1 || d == 2
            && g == 3;
        var xyz = b && (c || d
                          || e)
                    && g;
        var xyz = b && c ? 1 : 2;
        var xyz = b && d is C or D
                    && g;
        var xyz = b && d is C
            or D;
        var xyz = b && (c is D
                        or E)
                    && g;
        var xyz = b - d
                  + c;
        var xyz = b + d -
                  c;
        var xyz = b && d &&
                  c && e
                  && f;
        var xyz = aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa && bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb &&
                  cccccccccccccccccccccccccccccccc && ddddddddddddddd;
        var xyz = aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa &&
                  bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb && cccccccccccccccccccccccccccccccc;
        var xyz = aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa ||
                  bbbbbbbbbbbbbbbbbbbbbbbbbbb && cccccccccccccccccccccccccccccccc && ddddd;
        var xyz = aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa +
                  bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb * cccccccccccccccccccccccccccccccc;
    }
}

class C4
{
    void M()
    {
        var xyz = b && Foo(new X
                    {
                        A = 1
                    })
                    && c;
        var xyz = bbbbbb && Foo(new X
                         {
                             A = 1
                         })
                         && c;
        var xyz = Foo(new X
                  {
                      A = 1
                  })
                  && c;
        var xyz = Foo(new X
            {
                A = 1
            }) && b
               && c;
        var xyz = b && Foo(1,
            2);
        var xyz = b && Foo(1,
                        2)
                    && c;
        var xyz = b && d
                    && c;
        var xyz = b && Foo(1, 2)
                    && c;
        var xyz = b && Foo(1)
            .B();
        var xyz = b && Foo(1)
                        .B()
                    && c;
        var xyz = b && Foo(new X
            {
                A = 1
            })
            .B();
        var xyz = b + Foo(new X
                    {
                        A = 1
                    })
                    + c;
        var xyz = b + Foo(new X
                    {
                        A = 1
                    }) * 2
                    + c;
        var xyz = b || c && Foo(new X
                    {
                        A = 1
                    })
                    || c;
        return bbbbbb && Foo(new X
                      {
                          A = 1
                      })
                      && c;
        Foo(b && Foo(new X
              {
                  A = 1
              })
              && c);
        var xyz = b && y.Select(q =>
                    {
                        a();
                        b();
                    })
                    && c;
        var xyz = b &&
                  Foo(new X
                  {
                      A = 1
                  }) && c;
        var xyz = b ?? Foo(new X
            {
                A = 1
            })
            ?? c;
        var xyz = b && new X
                    {
                        A = 1
                    }
                    && c;
        var xyz = b && z is
                    {
                        A: 1
                    }
                    && c;
        var xyz = b && z is
        {
            A: 1
        };
        var xyz = b && new X
        {
            A = 1
        };
        if (bbbbbb && Foo(new X
                   {
                       A = 1
                   })
                   && c) a();
    }
}