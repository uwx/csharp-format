class C1
{
    void M()
    {
        x = Foo(new X
            {
                A = 1
            })
            .B();
        x = Foo(new X
        {
            A = 1
        }).B();
        x = Foo(new X
            {
                A = 1
            }).B()
            .C();
        x = Foo(new X
        {
            A = 1
        });
        Foo(new X
            {
                A = 1
            })
            .B();
        return Foo(new X
            {
                A = 1
            })
            .B();
        x = a.Foo(new X
            {
                A = 1
            })
            .B();
        x = a
            .Foo(new X
            {
                A = 1
            })
            .B();
        x = Foo(1, new X
            {
                A = 1
            })
            .B();
        x = Foo(new X
            {
                A = 1
            }, 1)
            .B();
        x = Foo(new[]
            {
                1
            })
            .B();
        x = Foo(new
            {
                A = 1
            })
            .B();
        x = Foo(y with
            {
                A = 1
            })
            .B();
        x = Foo(a switch
            {
                1 => 2
            })
            .B();
        x = Foo(a is
            {
                A: 1
            })
            .B();
        x = a.Select(q => new X
            {
                A = 1
            })
            .B();
        x = a.Select(q => new X
        {
            A = 1
        }).B();
        x = a
            .Select(q => new X
            {
                A = 1
            })
            .B();
        x = a.Select((q, r) => q with
            {
                A = 1
            })
            .B();
        x = Foo(Bar(new X
            {
                A = 1
            }))
            .B();
        x = Foo(new X
            {
                A = 1
            })
            + 2;
        x = Foo(new X
                {
                    A = 1
                }
                .C())
            .B();
        x = new List<int>
            {
                1
            }
            .Select(q => new Z
            {
                A = 1
            })
            .ToList();
    }
}

class C2
{
    void M()
    {
        var x1 = Foo(new X
        {
            A = 1
        });
        Foo(new X
        {
            A = 1
        });
        a.Foo(new X
        {
            A = 1
        });
        await a.Foo(new X
        {
            A = 1
        });
        return Foo(new X
        {
            A = 1
        });
        Foo(1, new X
        {
            A = 1
        });
        Foo(1,
            new X
            {
                A = 1
            });
        Foo(
            new X
            {
                A = 1
            });
        Foo(
            1, new X
            {
                A = 1
            });
        Foo(
                1, new X
                {
                    A = 1
                })
            .B();
        Foo(new X
            {
                A = 1
            },
            2);
        Foo(new X
        {
            A = 1
        }, new Y
        {
            A = 1
        });
        Foo(new X
            {
                A = 1
            }, new Y
            {
                A = 1
            })
            .B();
        Foo(Bar(new X
        {
            A = 1
        }));
        x = Foo(Bar(new X
        {
            A = 1
        }));
        x = Foo(new X
        {
            A = new Y
            {
                A = 1
            },
            B = Foo(new Y
            {
                A = 1
            }),
            C = Foo(new Y
                {
                    A = 1
                })
                .D()
        });
        x = Foo(new X
            {
                A = new Y
                {
                    A = 1
                }
            })
            .B();
        x = a[new X
        {
            A = 1
        }];
        x = (new X
        {
            A = 1
        });
        x = (new X
            {
                A = 1
            })
            .B();
        x = new Z(new X
        {
            A = 1
        });
        x = new Z(new X
            {
                A = 1
            })
            .B();
        x = new Z(new X
        {
            A = 1
        })
        {
            Q = 1
        };
        x = a.Foo(1).Bar(new X
        {
            A = 1
        });
        x = a.Foo(1).Bar(new X
        {
            A = 1
        }).Baz(new Y
        {
            A = 1
        });
        x = a.Foo(1)
            .Bar(new X
            {
                A = 1
            });
        x = b && Foo(new X
        {
            A = 1
        });
        x = b
            && Foo(new X
            {
                A = 1
            });
        x = b ?? Foo(new X
        {
            A = 1
        });
        x = b
            ? Foo(new X
            {
                A = 1
            })
            : 1;
        if (Foo(new X
            {
                A = 1
            })) a();
        x = q => Foo(new X
        {
            A = 1
        });
        x = a.Select(q =>
        {
            b();
            return new X
            {
                A = 1
            };
        });
        x = Foo([
            new X
            {
                A = 1
            }
        ]);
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
        x = new List<int>
            {
                1
            }
            .Select(q => new Z
            {
                A = 1
            })
            .ToList();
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
        x = Foo(new X
            {
                A = 1
            })
            .B();
        x = y.Select(q => { return 1; })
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
    void M()
    {
        y.Select(q =>
            {
                a();
                b();
            },
            (aaaaaaaaaaaaaaaa: this, bbbbbbbbbbbbbbbbbbbbbb: ccccccccccccccc, dddddddddddddddddd: eeeeeeeeeeeeeeeeeeeee,
                f: ggggg));
        y.Select(q =>
            {
                a();
                b();
            }, aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa, bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb,
            ccccccccccccccccccccccccc);
        Foo(new X
            {
                A = 1
            }, aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa, bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb,
            ccccccccccccccccccccccccc);
        Foo(new X
            {
                A = 1
            },
            (aaaaaaaaaaaaaaaa: this, bbbbbbbbbbbbbbbbbbbbbb: ccccccccccccccc, dddddddddddddddddd: eeeeeeeeeeeeeeeeeeeee,
                f: ggggg));
        y.Select(q =>
            {
                a();
                b();
            },
            Bar(aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa, bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb,
                cccccccccccccccccccc));
    }
}