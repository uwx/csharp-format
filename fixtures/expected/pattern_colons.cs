record P(int X, int Y);

class C
{
    bool Match(P p) => p is { X: 1, Y : 2 } or P(X: 1, Y : 2) or { X: 3, Y : 4 } or P(X: 5, Y : 6) or
        { X : > 1, Y: > 2 };

    bool Bare(P p) => p is P(X: 1, Y : 2);
    bool Group(P p) => p is (X: 1, Y : 2);
    bool Test(P p) => p switch { P(X: 1, Y : 2) => true, { X: 3, Y : 4 } => true, _ => false };

    int M(int x)
    {
        a:
        b :
        c :
        return F(x: 1) + F(x: 2);
    }

    int F(int x) => x;
}