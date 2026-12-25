using System.Collections.Generic;

record PatternPoint(int X, int Y);

class PatternSpacing
{
    bool Tight(PatternPoint p) => p is PatternPoint(1, 2);
    bool Spaced(PatternPoint p) => p is PatternPoint (X: > 0, Y: <= -1);
    bool Generic(KeyValuePair<int, int> p) => p is KeyValuePair<int, int> (1, 2);
    bool Slice(int[] xs) => xs is [_, .. [1, 2]] or [_, .. [>= 0]];
    bool Guard(int n) => n is not (>= -4 and < 0);
    int Arm(object v) => v switch { PatternPoint (0, _) => -1, _ => 0 };
}