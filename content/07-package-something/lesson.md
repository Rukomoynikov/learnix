# Package something

In the last chapter you built a derivation from scratch — you wrote the builder
script inline. Real projects start with **source files** on disk: a script, a
C program, a Rust crate. Your job as a Nix author is to describe how those
sources become an installable output in the `/nix/store`.

```
src/greet.sh          ← existing source (provided)
    ↓
solution.nix          ← your package description
    ↓
/nix/store/…-greet    ← built output with bin/greet
```

## Bringing source into the store

When you write `src = ./src` inside a derivation, Nix copies that path into the
`/nix/store` and exposes it to the builder as `$src`. Paths are relative to
`solution.nix`, so `./src` refers to the `src/` directory bundled with this
exercise.

## Installing a program

Unix programs conventionally live under `bin/` inside the output. A typical
builder:

1. Creates `$out/bin`
2. Copies (or compiles) the program there
3. Marks it executable with `chmod +x`

The grader will **build** your package and **run** `$out/bin/greet`, checking
that it prints the expected greeting.

## Notes

- Builds run **offline** — stick to plain `/bin/sh` and files already in the
  workspace.
- You do not need nixpkgs or `stdenv` yet; a `derivation { … }` with a shell
  builder is enough.
- Later chapters will introduce higher-level helpers once you have packaged a
  few things by hand.
