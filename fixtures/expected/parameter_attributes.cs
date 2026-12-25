class C
{
    void M1([Foo(1,
            2)]
        int p)
    {
    }

    void M2([Foo(1,
            2)]
        int p)
    {
    }

    void M3(int a, [Foo(1,
            2)]
        int p)
    {
    }

    void M4(int a, [Foo(1,
            2)]
        int p, int b)
    {
    }

    void M5([Foo(1,
            2)]
        int p, int b)
    {
    }

    void M6(int a,
        [Foo(1,
            2)]
        int p,
        int b)
    {
    }

    void M7([A] int p, [B] int q)
    {
    }

    void M8([A] int p)
    {
    }

    void M9(
        [Foo(1,
            2)]
        int p)
    {
    }

    void M10([Foo(1,
            2)]
        [B]
        int p)
    {
    }

    void M11([B]
        [Foo(1,
            2)]
        int p)
    {
    }

    void M12([A,
              B]
        int p)
    {
    }

    void M13([Foo(1,
            2)]
        params int[] p)
    {
    }

    void M14([Foo(new[]
        {
            1
        })]
        int p)
    {
    }

    C([Foo(1,
            2)]
        int p)
    {
    }

    int this[[Foo(1,
            2)]
        int p] => 1;

    int this[int a, [Foo(1,
            2)]
        int p] => 1;

    static C operator +([Foo(1,
            2)]
        C a, C b) => a;

    delegate void D([Foo(1,
            2)]
        int p);

    void N()
    {
        void L([Foo(1,
                2)]
            int p)
        {
        }

        x = ([Foo(1,
                2)]
            int p) => 1;
        x = (int a, [Foo(1,
                2)]
            int p) =>
        {
            a();
            b();
        };
    }

    void T2<[A] X>()
    {
    }
}

class E(
    [Foo(1,
        2)]
    int p);

class E2(
    int a,
    [Foo(1,
        2)]
    int p)
{
}

record R(
    [Foo(1,
        2)]
    int P);

record R2(
    int A,
    [Foo(1,
        2)]
    int P);

record R3([A] int P);

record R4([A] int P);

interface I
{
    void M([Foo(1,
            2)]
        int p);
}