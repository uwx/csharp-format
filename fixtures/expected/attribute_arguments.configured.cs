using System;

[assembly :Marker(order :1, Enabled = true)]
[module :Marker( )]

[AttributeUsage(AttributeTargets.All, AllowMultiple = true)]
public sealed class MarkerAttribute : Attribute
{
    public MarkerAttribute(int order = 0)
    {
    }

    public bool Enabled { get; set; }
}

[type :Marker]
public class Box<[typevar :Marker] T>
{
    [field :Marker( )] public T Value;

    [return :Marker(order :2)]
    [method :Marker]
    public T Get([param :Marker] T fallback) => Pick(value :fallback);

    private T Pick(T value) => value;

    public Func<int, int> Transform()
    {
        Func<int, int> transform = [Marker]([param :Marker] int x) => x;
        return transform;
    }
}