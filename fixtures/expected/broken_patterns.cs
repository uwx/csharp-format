class C1
{
    void M()
    {
        F(1, a.B.C(z => z.D == e.F) is
            { } s
            ? 1
            : 2);
        x = a is
            { } s
            ? 1
            : 2;
        x = a is
            { } s;
        x = a is
            { } s && b;
        x = b && a is
            { } s;
        x = b
            && a is
                { } s;
        x = b
            && (c ?? d)
            is { } s;
        x = b && (c ?? d)
            is { } s;
        if (a is
            { } s) b();
        if (a is not
            { A: 1 } s) b();
        if (b
            && a is
                { } s) b();
        if (b
            && a
                is { } s) b();
        return a is
            { } s;
        F(a is
            { } s);
        F(a is
            { } s, 1);
        F(() => a is
            { } s
            ? 1
            : 2);
        F(() => a
            is { } s
            ? 1
            : 2);
        F(() => a is
                { } s
                ? 1
                : 2
        );
        x = a is
        {
            A: 1
        } s;
        x = a is
            B s;
        x = a is
            B
            or C;
    }
}

class C2
{
    void M()
    {
        F(() => a
            ? 1
            : 2
        );
        F(() => a
            .B()
            .C()
        );
        F(() => a
                && b
        );
        F(() => a is B
            or C
        );
        F(() => a is
            B
        );
        F(() => a is B
            ? 1
            : 2
        );
        F(() => a is { }
            ? 1
            : 2
        );
        F(1, () => a is
                { } s
                ? 1
                : 2
        );
        F(a is
            { } s
        );
        F(a is
                { } s
                ? 1
                : 2
        );
        F(a
            ? 1
            : 2
        );
        F(q => q ?? a
            .B()
        );
        F(q => new X
            {
                A = 1
            }
        );
        F(() => a(1,
                2)
            .B()
        );
        F(() => a
            ? 1
            : 2);
    }
}

class C3
{
    void M()
    {
        x = b
            && (c ?? d)
            is { } s
            && e;
        x = b
            && (c)
            is not A;
        x = b
            && (c ?? d).E
            is { } s;
        x = b
            && (c ?? d) is
            { } s;
        x = b
            && !(c ?? d)
                is { } s;
        if (b
            && (c ?? d)
            is { } s) a();
        if (b
            || c
            && (c ?? d)
            is { } s) a();
        x = (c ?? d)
            is { } s;
        if ((c ?? d)
            is { } s) a();
    }
}