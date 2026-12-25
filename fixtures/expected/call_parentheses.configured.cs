using System;
using System.Collections.Generic;

class Keywords
{
    public int nameof (int n) => n;
}

class Calls
{
    Calls () : this (1)
    {
    }

    Calls (int x)
    {
    }

    int var (int n) => n;
    T Make<T> (T n) => n;
    int Empty<T> () => 0;

    int Run (int n)
    {
        var (x, y) = (n, 1);
        if(x > 0) x = this.var (x);
        while(y < 0) y++;
        return checked ( Make<int> (x) + Empty<int> () + new Keywords ().nameof (y) );
    }

    bool IsName (string text) => text switch { nameof ( Run ) => true, _ => false };
    string Name () => nameof ( Run );
    Type Type () => typeof ( int );
    int Size () => sizeof ( int );
    int Zero () => default ( int );
    List<int> Create (int n) => new List<int> (n);
    List<int> Create () => new ();
}