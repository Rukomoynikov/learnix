# let ... in

`let ... in` introduces local bindings that you can reuse in an expression:

```nix
let
  name = "Nix";
in
"Hello ${name}"
```

The part between `let` and `in` is a list of `name = value;` bindings. The
expression after `in` is the value the whole thing evaluates to.

## String interpolation

Inside a double-quoted string, `${ ... }` splices a value into the string:

```nix
let greeting = "Hello"; who = "world"; in "${greeting}, ${who}!"
# => "Hello, world!"
```

## Notes

- Bindings can refer to each other (order does not matter).
- `let` bindings are only visible inside their own expression.
