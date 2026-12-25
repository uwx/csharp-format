class Ranges
{
    int[] Slice(int[] values) => values[ .. ^ 2 ];
    int[] Bounded(int[] values) => values[1 .. 2];
    int[] Merge(int[] values) => [ ..values[1..],..[2,3] ];
    bool Match(int[] values) => values is [1,..var tail];
    bool Prefix(int[] values) => values is [ ..,1 ];
    bool Nested(int[][] values) => values is [..[1,2]];
    bool Parenthesized(int[][] values) => values is [ ..(null or []) ];
    System.Range[] Open(int end) => new System.Range[] { ..end , .. , end .. };
}
