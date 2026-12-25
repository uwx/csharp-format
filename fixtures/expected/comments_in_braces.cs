class C
{
    void M()
    {
        x = new X { A = 1, /*c*/ B = 2 };
        x = new X { A = 1 /*c*/ };
        x = new X { A = new Y { B = 1 /*c*/ }, C = 2 };
        x = new X { A = new Y { B = 1 }, /*c*/ C = 2 };
        x = new[] { 1, 2 /*c*/, 3 };
        x = new()
        {
            /*c*/
        };
        x = new List<int> { 1, /*c*/ 2 };
        x = new { A = 1, /*c*/ B = 2 };
        x = a with { A = 1 /*c*/ };
        Foo(new X { A = 1 /*c*/ }, 2);
        Foo(1, new X { A = 1 /*c*/ });
        int[] q = { 1, /*c*/ 2 };
        x = [1, /*c*/ 2];
        x = z is { A: 1 /*c*/ };
        x = z is X { A: 1 /*c*/ };
        x = z is { A: { B: 1 /*c*/ } };
        x = z is { A: 1 /*c*/ } && y;
        if (z is { A: 1 /*c*/ }) return;
        x = z is [1, /*c*/ 2];
        x = z switch { 1 => 2, /*c*/ _ => 3 };
        x = z switch { 1 => 2, _ => 3 };
        x = z switch { 1 => 2, _ => 3 /*c*/ };
        x = y => { a(); /*c*/ };
        x = y =>
        {
            /*c*/
            return 1;
        };
        x = delegate { a(); /*c*/ };
        x = new X /*c*/ { A = 1 };
        x = new X { A = F(1 /*c*/) };
        x = new X { A = (1 /*c*/) };
        x = new X { A = y => { a(); /*c*/ } };
        var s = $"{new X { A = 1 /*c*/ }} {F(new[] { 1 /*c*/ },
            2)}";
    }
}

class D
{
    int P => /*c*/ 1;
    int P1 => /*c*/1;

    int[] a =
    {
        /*c*/1, 2
    };

    int[] b =
    {
        /*c*/ 1, 2
    };

    int[] b1 =
    {
        /*c*/1 /*d*/
    };

    int P2
    {
        /*c*/
        get; /*d*/
        set;
    }

    int P3
    {
        /*c*/
        get; /*d*/
        set;
    }

    int P4
    {
        get;
        // own
        set;
    }

    int P5
    {
        get; // own
        set;
    }

    int P6
    {
        get; /* m
           n */
        set;
    }

    void M()
    {
        x = y => /*c*/a;
        x = y => /*c*/ a;
        x = y => /*c*/ { };
        x = new X
        {
            /*c*/A = 1
        };
        x = new X
        {
            /*c*/ A = 1
        };
        x = new X
        {
            /*c*/A = 1
        };
        x = z is
        {
            /*c*/ A: 1
        };
        x = z is
        {
            /*c*/A: 1
        };
        x = z switch
        {
            /*c*/1 => /*d*/2, _ => /*e*/ 3
        };
        /*c*/
        a();
        /*c*/
        a();
        if (x) /*c*/ a();
        a(); /*c*/
        b();
    }
}

class E1
{
    int[] a = { 1, /*c*/ 2 };
    X b = new X { A = 1 /*c*/ };

    int A
    {
        /*a*/
        get;
    }

    int B { get; /*b*/ }
    int D { get; set; /*b*/ }
    int E { get; /*a*/ private set; }
    int F { get /*a*/; set; }
    int G { private /*a*/ get; set; }
    int H { get; set; } /*x*/
    int I { get; /*1*/ /*2*/ set; }
    int J { get; /*1*/ [A] set; }

    int K
    {
        get { return 1; } /*c*/
        set { x = 1; }
    }

    int L
    {
        get => 1; /*c*/
        set => x = 1;
    }

    int M
    {
        /*1*/
        get; /*2*/
        set; /*3*/
    }

    event E N
    {
        add { } /*c*/
        remove { }
    }

    int this[int i] { get; /*c*/ set; }
    int O { get; set; } = /*c*/ 1;

    int P
    {
        get
        {
            /*c*/
            return 1;
        }
    }

    int Q
    {
        get { return 1; /*c*/ }
    }

    int R { get; /*a*/ set; }

    int S
    {
        /*a*/
        get;
        /*b*/
        set;
    }

    int T { get; /*a*/ set; /*b*/ }
}

enum E
{
    A, /*c*/
    B
}

interface I
{
    int P { get; /*c*/ set; }
}