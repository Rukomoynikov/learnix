# Functions

A Nix function is written `argument: body`:

```nix
x: x + 1        # a function that adds one
```

You call it by writing the function next to its argument:

```nix
(x: x + 1) 41   # => 42
```

## Attribute-set arguments

Functions very often take a single attribute set and destructure it:

```nix
{ a, b }:
  a + b
```

Called like:

```nix
(
  { a, b }: a + b
) { a = 10; b = 5; }   # => 15
```

This pattern (a function of an attribute set) is *everywhere* in Nix: packages,
modules and flake outputs are all functions of an attribute set.

## Notes

- Functions are values — you can pass them around and return them.
- Everything is curried: `a: b: a + b` is a function returning a function.
