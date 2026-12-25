class C1
{
    void M()
    {
        x = y.Select(q =>
        {
            return 1;
        })
        .B();
        x = y.Select(q =>
        {
            return 1;
        }).B();
        x = y.Select(q =>
        {
            return 1;
        });
        y.Select(q =>
        {
            return 1;
        })
        .B();
        y.Select(q =>
        {
            return 1;
        }).B();
        y.Select(q =>
        {
            return 1;
        });
        return y.Select(q =>
        {
            return 1;
        })
        .B();
        x = y.Select(q =>
        {
            a();
        })
        .B();
        x = y.Select(q =>
        {
            a();
            b();
        })
        .B();
        x = y.Select(q =>
        {
            if (a) b();
        })
        .B();
        x = y.Select(q =>
        {
            // c
            return 1;
        })
        .B();
        x = y.Select(q =>
        {
            
        })
        .B();
        x = y
        .Select(q =>
        {
            return 1;
        })
        .B();
        x = y.Select(q =>
        {
            return 1;
        })
        .Where(q =>
        {
            return 1;
        });
        x = y.Select(q =>
        {
            return 1;
        })
        .Where(q =>
        {
            return 1;
        })
        .B();
        x = y.Select(delegate
        {
            return 1;
        })
        .B();
        x = y.Select(1, q =>
        {
            return 1;
        })
        .B();
        x = y.Select(q =>
        {
            return 1;
        }, 1)
        .B();
        x = Foo(q =>
        {
            return 1;
        })
        .B();
        x = y.Select(q => {
            return 1; })
        .B();
        x = y.Select(q =>
        {
            return 1;
        })
        + 2;
        x = y.Select(async (q, r) =>
        {
            return qqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqq;
        })
        .B();
        x = y.Select(async (q, r) =>
        {
            return qqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqq;
        })
        .B();
    }
}

class C2
{
    void M()
    {
        x = q =>
        {
            return 1;
        };
        Action x9 = () =>
        {
            return 1;
        };
        x = y.Select(q =>
        {
            throw new Q();
        });
        x = y.Select(q =>
        {
            return;
        });
        x = y.Select(q =>
        {
            yield return 1;
        });
        x = y.Select(q =>
        {
            a = 1;
        });
        x = y.Select(q =>
        {
            await a();
        });
        x = y.Select(q =>
        {
            ;
        });
        x = y.Select(q =>
        {
            break;
        });
        x = y.Select(q =>
        {
            return a(1,
                2);
        });
        x = y.Select(q =>
        {
            a.B()
                .C();
        });
        x = y.Select(q =>
        {
            return new X { A = 1 };
        });
        x = y.Select(q =>
        {
            return new X
            {
                A = 1
            };
        });
        x = y.Select(q =>
        {
            return z.Select(r =>
            {
                return 1;
            });
        });
        x = y.Select(q =>
        {
            z.Select(r =>
            {
                a();
                b();
            });
        });
        x = y.Select(q =>
        {
            return 1; // c
        });
        x = y.Select(q =>
        {
            return 1;
            // c
        });
        x = y.Select(q =>
        {
            return /* c */ 1;
        });
        x = y.Select(q =>

        {

            return 1;

        });
        x = y.Select(q => // c
        {
            return 1;
        });
        x = y.Select((q,
            r) =>
        {
            return 1;
        });
        x = new X
        {
            A = q =>
        {
            return 1;
        },
            B = 1
        };
        Foo(1,
            q =>
        {
            return 1;
        },
            2);
        Foo(q =>
        {
            return 1;
        }, r =>
        {
            return 1;
        });
        Foo(
            q =>
        {
            return 1;
        }
        );
        x += (s, e) =>
        {
            return 1;
        };
        x = y.Select(q =>
        {
            goto a;
        });
        x = y.Select(q =>
        {
            int z() => 1;
        });
        x = y.Select(q =>
        {
            lock (a) b();
        });
        x = static q =>
        {
            return 1;
        };
    }
}

class C3
{
    int P
    {
        get
        {
            return a.Select(q =>
            {
                return 1;
            });
        }
    }
    int P2 { get { return a.Select(q => { return 1; }); } }
    int M()
    {
        x = delegate
        {
            return a.Select(q =>
            {
                return 1;
            });
        };
    }
    Func<int> f = () =>
    {
        return 1;
    };
    Func<int> P3 => () =>
    {
        return 1;
    };
}

class C4
{
    void M()
    {
        x = new X
        {
            A = q =>
        {
            return xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx;
        },
            B = 1
        };
  x = y.Select(q =>
        {
            return xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx;
        });
                    x = y.Select(q =>
        {
            return xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx;
        });
        x = y.Select(q =>
        {
            return z.Select(r =>
            {
                return xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx;
            });
        });
        x = y.Select(q =>
        {
            return z.Select(r =>
            {
                return xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx;
            });
        });
        x = y.Select(q =>
        {
            return z.Select(new X
        {
            A = 1
        });
        });
        x = y.Select(q =>
        {
            return z switch
        {
            1 => 2
        };
        });
        x = y.Select(delegate(int a)
        {
            return xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx;
        });
        x = y.Select(q => { a(); b(); });
        x = y.Select(q => { var z = 1; });
        x = y.Select(q => { if (a) b(); });
        x = y.Select(q => {a();
        });
        x = y.Select(q =>
            { return 1; });
        x = y.Select(q =>
            1);
    }
}
