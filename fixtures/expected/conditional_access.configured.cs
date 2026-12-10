using System . Collections . Generic;

class Indexes
{
    public int this[int i] => i + 1;
    public int? Read(int? [ ] a,int i) => a ? [ i ];
    public int? Length(int [ ] a) => a ? . Length;
    public int? Last(int [ ] [ ] a) => a ? [ 0 ] ? [ ^1 ];

    public int? Chained(int [ ] [ ] a) => a
            ? [ 0 ]
        ? [ ^1 ];

    public int? WithComment(int [ ] a) => a /*receiver*/ ? /*index*/ [ 0 ];
    public string Text(int [ ] a) => $"len={a ? . Length}:first={a ? [ 0 ]}";
    public int [ , ] Grid(int n) => new int[ n,n ];
    public Dictionary<int,int> Map() => new() { [ 0 ] = this [ 1 ] };
    public int [ ] Choose(bool first) => first ? [ 1 ] : [ 2 ];
}