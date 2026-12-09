# syntax=docker/dockerfile:1
# The vc image, ghcr.io/v007m/vc (D1024): vc, vibranium and vc-demo on distroless, run as nonroot.
#   docker run --rm -v "$PWD:/work" ghcr.io/v007m/vc run
# The release workflow (publish-docker.yml) copies in the binaries `dist build` made for
# x86_64/aarch64-unknown-linux-gnu (--build-arg BINARIES=prebuilt, from docker-bin/<arch>/).
# A plain `docker build .` builds them from source instead, web UI included (D310).
ARG BINARIES=source

FROM node:26.13.0-bookworm-slim@sha256:add5c17c14752c54d2f3d519ec46a3815684d41c33f198bcb09fb998f7dcbf68 AS web
WORKDIR /src
RUN npm install --global pnpm@12.16.1
COPY . .
RUN pnpm install --frozen-lockfile --filter web && pnpm --filter web run build

FROM rust:1.99-slim-bookworm@sha256:f2c004e3d2d8b547e8cf7ffbc29205385f4e71d23e53e4e383065db5e9f822cd AS source-bin
WORKDIR /src
COPY . .
COPY --from=web /src/web/build web/build
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --locked --profile dist -p vc-cli -p vc-demo --features vc-cli/web-ui \
    && mkdir -p /out \
    && cp target/dist/vc target/dist/vibranium target/dist/vc-demo /out/

FROM scratch AS prebuilt-bin
ARG TARGETARCH
COPY docker-bin/${TARGETARCH}/vc docker-bin/${TARGETARCH}/vibranium docker-bin/${TARGETARCH}/vc-demo /out/

FROM ${BINARIES}-bin AS binaries

FROM gcr.io/distroless/cc-debian12:nonroot@sha256:9dac0a79194e45a7da0158a9c6da57b217585af0786db3845d1f0ec1a0dd182f
LABEL org.opencontainers.image.source="https://github.com/v007m/vc-rs" \
      org.opencontainers.image.licenses="Apache-2.0" \
      org.opencontainers.image.description="Functional, contract and load tests of HTTP APIs, written as plain YAML."
COPY --from=binaries /out/ /usr/local/bin/
WORKDIR /work
USER nonroot:nonroot
ENTRYPOINT ["vc"]
CMD ["--help"]
