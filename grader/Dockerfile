# Grader image: an isolated Nix environment used to evaluate untrusted
# submissions. Pin the exact Nix version AND ideally the image digest for
# production so upstream changes can never silently change grading results.
FROM ghcr.io/nixos/nix:2.24.9

# Enable the features the graders rely on. Dependencies needed by exercises
# should be preloaded here so submissions can run with the network disabled.
RUN mkdir -p /etc/nix \
    && echo "experimental-features = nix-command flakes" >> /etc/nix/nix.conf \
    && echo "sandbox = true" >> /etc/nix/nix.conf

WORKDIR /workspace

# The Rust DockerSandbox mounts the submission read-only at /workspace and runs
# `nix-instantiate` on the trusted harness. There is deliberately no default
# ENTRYPOINT that executes submissions on its own.
