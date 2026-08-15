# Web application image (multi-stage). Note the grader runs in a *separate*
# Nix container (see grader/Dockerfile); this image only serves the app and
# shells out to `docker run` for each submission.
FROM rust:1-slim AS build
WORKDIR /app
COPY Cargo.toml Cargo.lock* ./
COPY src ./src
COPY migrations ./migrations
RUN cargo build --release

FROM debian:bookworm-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates docker.io \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=build /app/target/release/learnnix /usr/local/bin/learnnix
COPY content ./content
COPY templates ./templates
COPY static ./static
COPY migrations ./migrations
EXPOSE 3000
CMD ["learnnix"]
