# Builtins

Nix ships with a set of primitive operations under `builtins`. A few of the most
useful ones for working with lists:

```nix
builtins.map    (x: x * 2) [ 1 2 3 ]        # => [ 2 4 6 ]
builtins.filter (x: x > 1) [ 1 2 3 ]        # => [ 2 3 ]
builtins.length [ 1 2 3 ]                    # => 3
builtins.foldl' (acc: x: acc + x) 0 [1 2 3]  # => 6
```

- `map` transforms every element.
- `filter` keeps elements matching a predicate.
- `length` counts elements.
- `foldl'` reduces a list to a single value.

## Notes

- Combining `map` and `foldl'` lets you transform-then-reduce a list.
- `foldl'` is the strict fold; prefer it over `foldl` to avoid building up
  unevaluated thunks.
