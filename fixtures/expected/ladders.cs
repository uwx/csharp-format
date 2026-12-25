class C
{
    void M()
    {
        x = aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa ? bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb :
            cccccccccccccccccccccccccc ? ddddddddddddddddddddddd : eeeeeeeeeeeeeeeee;
        x = aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa ? bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb :
            cccccccccccccccccccccccccc ? ddddddddddddddddddddddd :
            eeeeeeeeeeeeeeeee ? ffffffffffffffffffffffffffffff : ggggggggggggggggg;
        x = a ? b :
            c ? d : Foo(1,
                2);
        x = a ? b :
            c ? d
                .E : f;
        x = a ? b :
            c ? d : f
                .E;
        x = a ? b :
            c ? d + e
                  + f : g;
        x = a ? b
            : c ? d : e;
        x = a ? b :
            c ? d : e;
        x = a
            ? b
            : c
                ? d
                : e;
        x = a ? b : c ? d : e;
        x = a
            ? b
            : c
                ? d
                : e;
        x = a ? b
            : c ? d
            : e;
        x = a ? b :
            c ? d :
            e;
        x = a ? b
            : c ? d
            : e;
        x = a ? b :
            c ? d :
            e;
        return a ? b :
            c ? d : Foo(1,
                2);
        Foo(1, a ? b :
            c ? d : Foo(1,
                2));
        Foo(p: a ? b :
            c ? d : e
                .F, q: 1);
        x = () => a ? b :
            c ? d : e
                .F;
        x = a ? b // c
            : c ? d // d
                // e
            : e;
        x = a ? b
            : c ? d
                // e
                // f
            : e;
        x = a
            ? b
            // e
            : e;
        x = a
            // e
            ? b
            : e;
        x = a
            ? b
            : // e
            e;
    }
}