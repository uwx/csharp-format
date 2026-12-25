class C
{
    void M()
    {
        var a = x
            ? 1
            : y
                ? 2
                : 3;
        var c = x
            ? y ? 2 : 4
            : z
                ? 5
                : 6;
        var d = x ? 1
            : y ? 2
            : 3;
        var f = x ? 1 :
            y ? 2 :
            3;
        var g = y ? 1 : 2;
        var l = x
            ? a.B
                .C()
            : 5;
        return x ? 1
            : y ? 2
            : 3;
    }
}