record P(int X, int Y);

class C
{
    bool Mixed(P p) => p is P(X : 1, Y: 2)
        or P(X : 3, Y: 4) and P(X : 5, Y: 6)
        or P(X : 7, Y: 8) and P(X : 9, Y: 10);

    bool Group(P p) =>
        p is (P(1, 2) or P(3, 4)) and (P(5, 6) or P(7, 8))
            or P(9, 10);

    bool Props(P p) => p is { X: 1, Y: 2 }
        or { X: 3, Y: 4 } and { X: 5, Y: 6 }
        or { X: 7, Y: 8 } and { X: 9, Y: 10 };

    bool Nested(P p) => p is
    {
        X: 100 or 200 or 300 or 400 or 500 or 600,
        Y : >= 1 and <= 100
    };
}