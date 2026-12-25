class C1
{
    void M()
    {
        Foo(Bar(1,
                2),
            3);
        Foo(Bar(1,
            2), 3);
        Foo(1, Bar(1,
                2),
            3);
        Foo(1, Bar(1,
                2), 3,
            4);
        Foo(Bar(1,
            2)
        );
        Foo(a.Bar(1,
            2)
        );
        Foo(a.Bar()
                .C(),
            3);
        Foo(a.Bar()
            .C(), 3);
        Foo(a[1,
                2],
            3);
        Foo((1,
                2),
            3);
        Foo(new Bar(1,
                2),
            3);
        Foo(Bar(Baz(1,
                    2),
                3),
            4);
        Foo(Bar(Baz(1,
                2)),
            4);
        Foo(Bar(1,
                2), Baz(3,
                4),
            4);
        x = Foo(Bar(1,
                2),
            3).B();
        x = Foo(Bar(1,
                    2),
                3)
            .B();
        Foo(Bar(1,
                2),
            Baz(3,
                4));
        x = a + Foo(Bar(1,
                2),
            3);
        x = a + Foo(Bar(1,
                      2),
                  3)
              + c;
        Foo((q,
                r) => 1,
            3);
        Foo(a
                ? b
                : c,
            3);
        Foo(a &&
            b,
            3);
        Foo(a is B or
                C,
            3);
        x = new X(Bar(1,
                    2),
                3)
            { A = 1 };
        if (Foo(Bar(1,
                    2),
                3)) a();
    }
}

class C2
{
    void M()
    {
        x = y.Select(q => // c
        {
            return 1;
        });
        x = y.Select(q => // c
        {
            a();
            b();
        });
        x = y.Select((q,
            r) =>
        {
            return 1;
        });
        x = y.Select((q,
            r) =>
        {
            a();
            b();
        });
        x = y.Select((q,
            r) => 1);
        x = y.Select(1, (q,
            r) =>
        {
            a();
            b();
        });
        x = (q,
            r) =>
        {
            a();
            b();
        };
        Foo( /* c */ q =>
        {
            a();
            b();
        });
        Foo( /* c */ q => 1);
        Foo( /* c */ 1);
        Foo( /* c */ new X
        {
            A = 1
        });
        Foo(q /* c */ =>
        {
            a();
            b();
        });
        Foo(q =>
        {
            a();
            b();
        } /* c */);
        Foo( // c
            q =>
            {
                a();
                b();
            });
        Foo(1, Bar(q =>
                {
                    a();
                    b();
                }
            )
        );
        Foo(Bar(q =>
                {
                    a();
                    b();
                }
            )
        );
        Foo(1, Bar(q => 1
            )
        );
        Foo(1, Bar(1
            )
        );
        Foo(1, Bar(1, 2
            )
        );
        Foo(1,
            Bar(1, 2
            )
        );
        Foo(1
        );
        Foo(1, 2
        );
        Foo(Bar(1
        ));
        x = Foo(1, 2
        ).Bar();
    }
}

class C3
{
    void M()
    {
        x = b && y.Select(q =>
        {
            a();
            b();
        });
        x = b && y.Select(q =>
            {
                a();
                b();
            }).B()
            .C();
        x = b && Foo(new X
            {
                A = 1
            }).B()
            .C();
        x = b && c.Foo(1, new X
        {
            A = 1
        });
        x = b + Foo(new X
        {
            A = 1
        }) + 2;
        x = b && Foo(new X
              {
                  A = 1
              })
              && c;
        return b && Foo(new X
        {
            A = 1
        });
        x = Foo(b && Bar(new X
        {
            A = 1
        }));
        x = Foo(b && Bar(new X
            {
                A = 1
            }))
            .B();
        x = q => b && Foo(new X
        {
            A = 1
        });
        x = q => b && Foo(new X
            {
                A = 1
            })
            .B();
        if (b && Foo(new X
            {
                A = 1
            })) a();
        while (Foo(q =>
               {
                   a();
                   b();
               })) a();
        foreach (var z in Foo(new X
                 {
                     A = 1
                 })) a();
        using (Foo(new X
               {
                   A = 1
               })) a();
        Foo(1, q =>
        {
            a();
            b();
        });
        Foo(q =>
        {
            a();
            b();
        }, 1);
        Foo(q =>
            {
                a();
                b();
            },
            1);
        Foo(1,
            q =>
            {
                a();
                b();
            });
        Foo(1, q =>
            {
                a();
                b();
            })
            .B();
        Foo(q =>
        {
            a();
            b();
        }, r =>
        {
            a();
            b();
        });
        Foo(z: q =>
        {
            a();
            b();
        });
        Foo( /* c */ q =>
        {
            a();
            b();
        });
        Foo(q =>
            {
                a();
                b();
            }
        );
        Foo(q =>
        {
            a();
            b();
        });
        Foo(q => { a(); }
        );
        Foo(q => { a(); });
        Foo(q => a()
        );
        Foo(
            1
        );
        Foo(q => { a(); }
        );
        Foo(1, new X
            {
                A = 1
            }
        );
        Foo(new X
            {
                A = 1
            }
        );
        Foo(async q =>
        {
            await a(new X
            {
                A = 1
            });
        });
    }
}

class C4
{
    void M()
    {
        x = y.Select(q => { return xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx; });
        x = y.Select(q => { return xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx; });
        x = y.Select(q => { return xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx; });
        x = y.Select(q =>
        {
            return xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx;
        });
        x = y.Select(q =>
        {
            return xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx;
        });
        x = y.Select(q =>
        {
            return xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx;
        });
        x = y.Select(q => { return xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx; })
            .B();
        x = y.Select(q => { return xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx; })
            .B();
        x = y.Select(q => { return xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx; })
            .B();
        x = y.Select(q =>
            {
                return xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx;
            })
            .B();
        x = y.Select(q =>
            {
                return xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx;
            })
            .B();
        x = y.Select(q =>
            {
                return xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx;
            })
            .B();
        x = y.Select(q => { return xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx; }).B();
        x = y.Select(q => { return xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx; }).B();
        x = y.Select(q => { return xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx; }).B();
        x = y.Select(q =>
        {
            return xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx;
        }).B();
        x = y.Select(q => { return xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx; })
            .B();
        x = y.Select(q => { return xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx; })
            .B();
        x = q => { return xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx; };
        x = q => { return xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx; };
        x = q => { return xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx; };
        x = q =>
        {
            return xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx;
        };
        x = q =>
        {
            return xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx;
        };
        x = q =>
        {
            return xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx;
        };
        y.Select(q => { return xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx; }, 1);
        y.Select(q => { return xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx; }, 1);
        y.Select(q => { return xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx; }, 1);
        y.Select(q => { return xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx; },
            1);
        y.Select(q => { return xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx; },
            1);
        y.Select(q => { return xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx; },
            1);
    }
}