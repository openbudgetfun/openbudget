# syntax=docker/dockerfile:1
#
# The container for openbudget_kit, written by `leptoskit generate deploy`. It's yours
# to edit: running the generator again keeps your changes unless you pass
# --force. LeptosKit Cloud builds it with the repository root as the context
# (`[cloud].context = "."`), so the app, its icon in `brand/`, and the
# workspace crates are copied from the repository root:
#
#   docker build -t openbudget_kit .
#
# The first stage runs `leptoskit build --release`, as you would on your
# machine. The second runs the server as an unprivileged user that writes
# nothing to the image's filesystem, so it works with a read-only root
# filesystem.

# The Rust release that builds the app. `1` is the latest stable; pin one,
# such as 1.96, to build the same way every time.
ARG RUST_VERSION=1.98.0
# The LeptosKit commit whose CLI builds the app. Keep it the same as `rev` under
# `[patch.crates-io]` in Cargo.toml.
ARG LEPTOSKIT_REV=0d53b7f37348cf7c54abb6d946279fb537a90e95
# binaryen's wasm-opt shrinks the release client.
ARG BINARYEN_VERSION=132
# esbuild minifies the release client's JavaScript.
ARG ESBUILD_VERSION=0.27.2

FROM rust:${RUST_VERSION}-bookworm AS build
ARG LEPTOSKIT_REV
ARG BINARYEN_VERSION
RUN curl --fail --silent --show-error --location --retry 5 --retry-all-errors \
      --output /tmp/binaryen.tar.gz \
      "https://github.com/WebAssembly/binaryen/releases/download/version_${BINARYEN_VERSION}/binaryen-version_${BINARYEN_VERSION}-$(uname -m)-linux.tar.gz" \
 && tar -xzf /tmp/binaryen.tar.gz -C /opt \
 && rm /tmp/binaryen.tar.gz \
 && ln -s "/opt/binaryen-version_${BINARYEN_VERSION}/bin/wasm-opt" /usr/local/bin/wasm-opt
ARG ESBUILD_VERSION
RUN case "$(uname -m)" in \
      x86_64) package=linux-x64 checksum=4ac0a36a8573ef6b612263661e7c77343a38789485344e1875cf33a498292310 ;; \
      aarch64) package=linux-arm64 checksum=c9e85311c05560f3659902c605434a890c47bc2b18a740ef21661e4968543824 ;; \
      *) echo "unsupported architecture: $(uname -m)" >&2; exit 1 ;; \
    esac \
 && curl --fail --silent --show-error --location --retry 5 --retry-all-errors \
      --output /tmp/esbuild.tgz \
      "https://registry.npmjs.org/@esbuild/${package}/-/${package}-${ESBUILD_VERSION}.tgz" \
 && echo "${checksum}  /tmp/esbuild.tgz" | sha256sum --check --strict \
 && tar -xzf /tmp/esbuild.tgz -C /opt \
 && mv /opt/package "/opt/esbuild-${ESBUILD_VERSION}" \
 && rm /tmp/esbuild.tgz \
 && ln -s "/opt/esbuild-${ESBUILD_VERSION}/bin/esbuild" /usr/local/bin/esbuild
RUN cargo install leptoskit_cli --locked \
      --git https://github.com/leptoskit/leptoskit --rev "${LEPTOSKIT_REV}"
WORKDIR /src
# The toolchain file picks the toolchain everything below uses.
COPY rust-toolchain.toml ./
RUN rustup target add wasm32-unknown-unknown
# The repository root is the build context. `.dockerignore` keeps local builds,
# databases, and secret files out of the image.
COPY . .
# The browser and API must share the provider return origin. This is a public
# build setting. Provider credentials are supplied only to the running server.
ARG OPENBUDGET_API_URL
# The cache mounts keep downloaded crates and compiled dependencies between
# builds. The server is copied out, since the target directory is a cache.
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    --mount=type=cache,target=/src/.leptoskit \
    leptoskit build --release --platform web --app-target web \
 && cp target/release/openbudget_kit /usr/local/bin/openbudget_kit

FROM debian:bookworm-slim
# curl answers the health check, and `app` is the unprivileged user the
# server runs as, with uid and gid 10001. pdftoppm (poppler-utils) and
# tesseract with its English data read receipt photos and scanned pages on
# the server; without them that reading is off.
RUN apt-get update \
 && apt-get install --yes --no-install-recommends curl poppler-utils tesseract-ocr tesseract-ocr-eng \
 && rm -rf /var/lib/apt/lists/* \
 && groupadd --system --gid 10001 app \
 && useradd --system --uid 10001 --gid app --no-create-home app
WORKDIR /app
COPY --from=build /usr/local/bin/openbudget_kit /app/server
COPY --from=build /src/dist/web /app/dist
# What `leptoskit serve` sets from leptoskit.toml, for a container: listen on
# every interface, and serve the site from /app/dist.
ENV LEPTOS_ENV=PROD \
    LEPTOS_OUTPUT_NAME=openbudget_kit_app \
    LEPTOS_SITE_ROOT=/app/dist \
    LEPTOS_SITE_PKG_DIR=pkg \
    LEPTOS_SITE_ADDR=0.0.0.0:3000
# These secrets come from the environment when the container starts, never
# from this file:
#   DATABASE_URL
USER 10001:10001
EXPOSE 3000
HEALTHCHECK --interval=10s --timeout=3s --start-period=30s --retries=3 \
  CMD ["curl", "--fail", "--silent", "--output", "/dev/null", "http://127.0.0.1:3000/healthz"]
CMD ["/app/server"]
