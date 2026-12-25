class Operators
{
    int Negate(int x) => - - x;
    int Positive(int x) => + + x;
    int Decrement(int x) => - -- x;
    int Increment(int x) => + ++ x;
    bool Both(bool flag) => ! ! flag;
    int Complement(int x) => ~ ~ x;
    int Cast(long x) => (int) - x;
    int Subtract(int x, int y) => (x) - y;
    bool Check(object x) => x !is string;
    string Text(object x) => x ! . ToString();
}
