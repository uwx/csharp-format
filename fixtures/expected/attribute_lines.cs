class C
{
    [Foo(1,
        2)]
    int a;

    [Foo(1,
        2)]
    int b;

    [Foo] int c;
    [Foo] int d;

    [Foo(1,
        2)]
    [Bar]
    int e;

    [Foo(new[]
    {
        1
    })]
    int f;

    [Foo,
     Bar]
    int g;

    [Foo] [Bar] int h;

    [Foo("a" +
         "b")]
    int i;

    [Foo(1,
        2)]
    event E ev;

    [Foo(1,
        2)]
    void N()
    {
    }

    [Foo(1,
        2)]
    int P { get; set; }
}

enum E
{
    [Foo(1,
        2)]
    A,
    [Foo] B,
    [Foo] D
}