unsafe struct Cell<T> where T : unmanaged
{
    public T Value;
}

unsafe class Types
{
    delegate*unmanaged[Cdecl]<int,void> Callback;
    delegate  *  managed <  int , void  > Spaced;
    delegate*<Cell<int> , Cell<int> > Nested;
    Cell<Cell<int>> * Pointer;
    (  int Left , int Right  ) Pair;
    (int,int) Read(( int , int ) p) => ( p.Item1 ,p.Item2 );
    int[,] NewGrid() => new int [ 2,3 ];
    int[] Empty() => new int [] {};
}
