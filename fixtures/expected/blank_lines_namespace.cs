#pragma warning disable
namespace Q;

class A
{
}

class B
{
}

public sealed class C : D
{
    int a;


    int b;

    void M()
    {
    }


    void N()
    {
    }
}

public sealed class E
{
}

class F
{
    /// <summary>x</summary>
    // --- y ---
    void M()
    {
    }

    /// <summary>x</summary>
    void N()
    {
    }

    // y

    void O()
    {
    }
}