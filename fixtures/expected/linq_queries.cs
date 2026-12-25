using System.Collections.Generic;
using System.Linq;

class Queries
{
    int[] numbers = { 1, 2, 3 };

    IEnumerable<int> Matches() => from x in numbers
        join y in numbers
            on x
            equals y
            into matches
        where matches.Any()
        select x;

    IEnumerable<int> Groups() => from x in numbers
        group x by x % 2
        into g
        orderby g.Key
            descending
        select g.Count();

    IEnumerable<int> Nested() => from x in numbers
        where (from y in numbers
            where y == x
            select y).Any()
        select x;

    IEnumerable<int> Values() => from x in numbers
        let values = numbers.Where(candidate => numbers.Contains(candidate + x)).Select(candidate => candidate + x)
            .Distinct()
        select values.Count();

    IEnumerable<int> Names() => from @descending in numbers
        orderby @descending
        select @descending;
}