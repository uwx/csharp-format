class A1
{
    int a;

    int b; //x

    // own
    int c;
}

class A3
{
    int a;

    int b;

    // own
    int c;
}

class A6
{
    int a; //1
    int b; //2

    /// <summary>x</summary>
    int c;
}

class A7
{
    int a; //1

    int b; /*2*/

    /* own */
    int c;
}

class A9
{
    int a; //1

    int b; //2
    // own
}

class A9X
{
    int q;
}

class B1
{
    int a; //1
    int b; //2

    int c; //3

    // own
    int d; //4

    int e; //5

    // own
    int f;
}

class B2
{
    int P { get; set; } //1

    int Q { get; set; } //2

    // own
    void M(); //3

    void N(); //4

    // own
    int f;
}

class B3
{
    int a; //1
    [A] int b; //2

    int c; //2

    // own
    int d;
}

class B6
{
    int a;

    int c; /* m
     n */

    int d;

    int P => 1; /* m
     n */

    int e;
}

class C1
{
    int a;
    int b;
    // own

    int c;
    int d;
}

class C2
{
    int a;

    int b;
    // own
}

class C7
{
    // lead
    int a;

    int b;

    // own
    int c;

    [A] int d;

    // own
    int e;
}

class C8
{
    abstract void a();

    abstract void b();

    // own
    int P => 1;

    int Q => 1;

    // own
    event E e;

    event E f;

    // own
    delegate void D();

    delegate void D2();

    // own
    C8()
    {
    }

    void M()
    {
    }

    // own
    void N()
    {
    }
}

class D3
{
    int a;

    int b;

    // own
    /// <summary>x</summary>
    int c;

    int d;
    // own
    // own 2

    // third
    int e;

    int f; // t

    // u
    int g;
}

class ACC
{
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
}