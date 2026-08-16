# Derivations

So far you have written Nix *expressions* that evaluate to values — numbers,
strings, lists, attribute sets. That is the Nix **language**.

Now we move to the Nix **package manager**. Its central concept is the
**derivation**: a precise, reproducible description of *how to build something*.
A derivation is itself just a value you construct with the built-in
`derivation` function; realising ("building") it produces a path in the
`/nix/store`.

```
expression
    ↓        (evaluate)
derivation
    ↓        (build)
/nix/store/…-hello
```

## The `derivation` builtin

At its core a derivation needs three things:

```nix
derivation {
  name = "hello";                 # the store path will be …-hello
  system = builtins.currentSystem; # which platform to build for
  builder = "/bin/sh";            # the program that performs the build
  args = [ "-c" "echo hi > $out" ];# how to run the builder
}
```

When Nix builds this derivation it runs the `builder` with `args`. The builder
is expected to create the output at the path given in the `$out` environment
variable. Here we ask `/bin/sh` to write a file.

## Notes

- `$out` is provided by Nix. Whatever the builder writes there becomes the
  build output in the `/nix/store`.
- Builds run **offline** and **isolated**: you cannot download anything, so keep
  the builder self-contained (a plain `echo` is fine).
- The result is content-addressed and reproducible — the same inputs always
  produce the same store path.
