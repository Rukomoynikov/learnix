# Values: lists and attribute sets

Beyond primitives, Nix has two essential compound values.

## Lists

Space-separated, inside square brackets:

```nix
[ 1 2 3 ]
[ "a" "b" "c" ]
```

## Attribute sets

Key/value maps, written with `name = value;` pairs inside braces:

```nix
{
  name = "nix";
  awesome = true;
}
```

You read a field with a dot: `mySet.name`.

## Notes

- Every attribute assignment ends with a semicolon `;`.
- Lists are **not** comma separated.
- Attribute sets are the backbone of Nix — packages, configs and flakes are all
  just attribute sets.
