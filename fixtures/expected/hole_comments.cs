class C
{
    void M()
    {
        var a = $"{ /*c*/i} { /*c*/i} { /*c*/i} {i /*c*/} {i /*c*/} {i /*c*/ }";
        var b =
            $"{i /*c*/ + /*d*/j} {i /*c*/ + /*d*/ j} {i /*c*/ + j} {F( /*c*/a, b)} {F(a /*c*/, b)} {F(a, /*c*/b)} {F(a, b /*c*/)}";
        F( /*c*/a, b);
        F(a /*c*/, b);
        F(a, /*c*/b);
        F(a, b /*c*/);
        G( /*c*/ a);
        G(a /*c*/);
        x = /*c*/a;
        x = a /*c*/ + /*d*/b;
        x = a /*c*/;
        x = a /*c*/;
        var d = $"{ /*a*/ /*b*/i} { /*a*/ /*b*/i} {i /*a*/ /*b*/}";
        var e = $@"{i + 1 // c
        }";
        var f = $@"{ // c
            i + 1}";
        var g = $"{F( /*c*/)} {a[ /*c*/0]} {new[] { /*c*/1 }} {( /*c*/a)}";
    }
}