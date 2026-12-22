FROM docker.io/library/rust:1.100.0-slim-trixie

# Build dependencies for the checksummed GNU M4 1.4.21 reference,
# plus tools the official suite and starter harness need.
RUN apt-get update && apt-get install -y --no-install-recommends \
    python3 ca-certificates curl make xz-utils gcc libc6-dev \
    && rm -rf /var/lib/apt/lists/*

RUN rustup component add clippy

ARG GNU_VERSION=1.4.21
ARG GNU_SHA256=f25c6ab51548a73a75558742fb031e0625d6485fe5f9155949d6486a2408ab66
ARG GNU_TARBALL=m4-1.4.21.tar.xz
RUN curl -fsSL -o /tmp/gnu.tarball "https://ftpmirror.gnu.org/gnu/m4/m4-1.4.21.tar.xz" \
    && echo "${GNU_SHA256}  /tmp/gnu.tarball" | sha256sum -c \
    && mkdir /tmp/gb && tar -xJf /tmp/gnu.tarball -C /tmp/gb \
    && cd /tmp/gb/m4-1.4.21 && ./configure --prefix=/usr/local >/dev/null && make -j"$(nproc)" >/dev/null && make install >/dev/null \
    && /usr/local/bin/m4 --version | head -n 1 \
    && cd / && rm -rf /tmp/gb /tmp/gnu.tarball

WORKDIR /work
