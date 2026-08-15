# What is Nix?

Nix is two things at once:

- a **programming language** for describing configurations and packages, and
- a **package manager** that builds those descriptions reproducibly.

In these first chapters we focus on the *language*. Everything in Nix is an
**expression** that evaluates to a **value**.

## Examples

```nix
1 + 2        # => 3
"hello"      # => "hello"
true         # => true
3 * 14       # => 42
```

A `.nix` file *is* an expression. When you `import` a file, you get back the
value that the expression evaluates to.

## Notes

- Nix is a *pure*, *lazy*, *functional* language — no statements, only
  expressions.
- Numbers, strings and booleans are the primitive value types.
