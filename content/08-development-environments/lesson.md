# Development Environments

Nix makes it easy to create **reproducible development environments** that include all the tools and dependencies your project needs. This eliminates "it works on my machine" problems and ensures every developer has the same setup.

## `shell.nix`: The Developer's Entry Point

A `shell.nix` file describes a development environment. When you run `nix-shell`, Nix:

1. Evaluates the expression in `shell.nix`
2. Builds or fetches all declared dependencies
3. Drops you into a shell with those tools available
4. Cleans up everything when you exit

```nix
# Example: A simple development environment
let
  pkgs = import <nixpkgs> {};
in
pkgs.mkShell {
  buildInputs = [
    pkgs.git
    pkgs.nodejs
    pkgs.python3
  ];
}
```

## `mkShell`: The Builder

The `pkgs.mkShell` function creates a development environment. Its main arguments:

- `buildInputs`: A list of packages to include (like `git`, `nodejs`, `python`)
- `shellHook`: Bash commands to run when entering the shell
- `nativeBuildInputs`: Build-time dependencies
- `propagatedBuildInputs`: Packages that should be available to downstream environments

## The `devShells` Output

In a modern Nix flake, development environments are exposed through the `devShells` output:

```nix
{
  description = "My project";

  outputs = { self, nixpkgs }: {
    devShells.x86_64-linux.default = nixpkgs.legacyPackages.x86_64-linux.mkShell {
      buildInputs = [ nixpkgs.legacyPackages.x86_64-linux.hello ];
    };
  };
}
```

Then use `nix develop` to enter the environment.

## Why Development Environments Matter

1. **Reproducibility**: Everyone gets identical tool versions
2. **Isolation**: Project dependencies don't conflict with system packages
3. **Declarative**: The environment is defined in code, not manual setup
4. **Portable**: Works across Linux, macOS, and even CI systems

## Real-World Example

```nix
# shell.nix for a web project
{ pkgs ? import <nixpkgs> {} }:

pkgs.mkShell {
  buildInputs = [
    pkgs.nodejs-18_x
    pkgs.yarn
    pkgs.postgresql
    pkgs.redis
  ];

  shellHook = ''
    echo "🚀 Starting development environment"
    export DATABASE_URL="postgres://localhost:5432/mydb"
    export REDIS_URL="redis://localhost:6379"
  '';
}
```

## Notes

- Use `nix-shell` for traditional Nix projects
- Use `nix develop` for flake-based projects
- Development environments are **ephemeral** — changes don't affect your system
- You can have multiple environments (e.g., `shell.nix`, `shell-python.nix`)

In this chapter, you'll create a development environment that exposes several required tools for a project team.
