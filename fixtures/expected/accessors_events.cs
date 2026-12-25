class C
{
    int P
    {
        set
        {
            if (x) y = 1;
        }
    }

    int P2
    {
        set
        {
            foreach (var x in y) y = 1;
        }
    }

    int P3
    {
        set
        {
            var q = 1;
        }
    }

    int P4
    {
        set { y(() => { a = 1; }); }
    }

    int P5
    {
        set { ; }
    }

    string I.Name
    {
        get { return A.MetadataName; }
    }

    [A] [B] public int a;

    /// <summary>x</summary>
    [field: NonSerialized]
    public event Foo A;

    [field: NonSerialized] public event Foo B;

    [A]
    public int b => c
        ? 1
        : 2;
}