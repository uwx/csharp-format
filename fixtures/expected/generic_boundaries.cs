using System.Collections.Generic;

unsafe class Types
{
    List<List<List<int>>> nested;
    delegate*<List<int>, List<int> > callback;
    int?[] values;
    int Shift(int n) => n >> 2;
    uint Unsigned(int n) => (uint)n >>> 2;
    int? Get(int?[] xs) => xs?[0];
}