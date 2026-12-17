# syntax=docker/dockerfile:1.7
#
# Central reef, all in one: reef-app's server with shoal's engine in its own process, serving the
# app and the JSON API on one port, beside the stamped CLI it hands its users and reef-serve for
# `reef-serve recover`. It builds what `reefadm deploy` builds (crates/reefadm/src/compile.rs),
# from the shoal and glommio commits central/sources.toml pins, and lays them out as a reefadm
# release is laid out. GitHub builds it on each push to main and CentralizedPlanner
# (.github/workflows/image.yml) and publishes it as ghcr.io/mjcarson/reef. The book's "In a
# container" page says how to pull or build it and run it. From the repo's root:
#
#   docker build -f deploy/docker/Dockerfile -t reef \
#     --build-arg REEF_COMMIT=$(git rev-parse HEAD) \
#     --build-arg REEF_COMMITTED=$(git show -s --format=%ct HEAD) .
#
# The servers are built for a CPU class, `REEF_CPU`, not the builder's `native`, so the image runs
# on any x86-64 CPU of that class with AES-NI, which shoal's hashing needs.

ARG UBUNTU=ubuntu:26.04

# The toolchains: reefadm's packages, rustup's stable with musl for the static CLI, and dx
FROM ${UBUNTU} AS toolchains
ENV DEBIAN_FRONTEND=noninteractive
RUN apt-get update -q \
    && apt-get install -q -y --no-install-recommends \
        build-essential ca-certificates cmake curl git libssl-dev musl-tools pkg-config python3 \
    && rm -rf /var/lib/apt/lists/*
ENV RUSTUP_HOME=/usr/local/rustup \
    CARGO_HOME=/usr/local/cargo \
    PATH=/usr/local/cargo/bin:$PATH
RUN curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \
        | sh -s -- -y --profile minimal --default-toolchain stable --no-modify-path \
    && rustup target add x86_64-unknown-linux-musl --toolchain stable
# dx exactly as reef-app's Dioxus needs it, built on stable as reefadm builds it
ARG DX=0.7.10
RUN cargo +stable install dioxus-cli --version ${DX} --locked \
    && rm -rf /usr/local/cargo/registry /usr/local/cargo/git

# The pins: the nightly central/sources.toml names, with wasm for the app's browser half, and
# shoal and glommio cloned beside where reef goes, at their pinned commits
FROM toolchains AS sources
COPY central/sources.toml deploy/docker/fetch-sources.py /src/pins/
RUN nightly=$(python3 /src/pins/fetch-sources.py toolchain /src/pins/sources.toml) \
    && rustup toolchain install "$nightly" --profile minimal --target wasm32-unknown-unknown \
    && echo "$nightly" > /src/pins/nightly \
    && stable=$(rustc +stable --version | cut -d' ' -f2) \
    && wanted=$(python3 /src/pins/fetch-sources.py stable /src/pins/sources.toml) \
    && if ! dpkg --compare-versions "$stable" ge "$wanted"; then \
        echo "stable is $stable, but central/sources.toml needs $wanted or later" >&2; exit 1; \
    fi
RUN python3 /src/pins/fetch-sources.py fetch /src/pins/sources.toml /src

# The builds, each as compile.rs runs it, into /out as a reefadm release is laid out
FROM sources AS build
# the commit the CLI is stamped with, and that commit's time, which `reef version` prints and
# its updater orders builds by; the server hands its users no CLI that isn't stamped
ARG REEF_COMMIT
ARG REEF_COMMITTED
# the x86-64 level the servers are built for: x86-64-v2 runs on any x86-64 with AES-NI, and
# x86-64-v3 suits nodes that all have AVX2
ARG REEF_CPU=x86-64-v2
RUN if [ -z "${REEF_COMMIT}" ]; then \
        echo "set --build-arg REEF_COMMIT=\$(git rev-parse HEAD): the server hands its users" \
            "only a stamped CLI" >&2; \
        exit 1; \
    fi
COPY . /src/reef
WORKDIR /src/reef
# glommio's build compiles the liburing fetched with it rather than fetching its own, and every
# build drops whatever would override the workspaces' own settings
ENV GLOMMIO_LIBURING_DIR=/src/glommio/glommio/liburing
# the CLI, on stable, static for musl, stamped and stripped
RUN --mount=type=cache,id=reef-cargo-registry,target=/usr/local/cargo/registry \
    --mount=type=cache,id=reef-target,target=/src/reef/target \
    env -u RUSTFLAGS -u CARGO_ENCODED_RUSTFLAGS -u CARGO_BUILD_RUSTFLAGS -u CARGO_TARGET_DIR \
        REEF_COMMIT="${REEF_COMMIT}" ${REEF_COMMITTED:+REEF_COMMITTED="${REEF_COMMITTED}"} \
        CARGO_PROFILE_RELEASE_STRIP=symbols \
        cargo +stable build --release --locked --target x86_64-unknown-linux-musl -p reef \
    && install -D -m 0755 target/x86_64-unknown-linux-musl/release/reef /out/bin/reef
# reef-serve, on the pinned nightly with shoal's engine, from central, for the CPU class: the
# class's flags go after central/.cargo/config.toml's `-Ctarget-cpu=native`, for the host's
# triple alone, so the last target-cpu is the class's and the browser's wasm never gets them
RUN --mount=type=cache,id=reef-cargo-registry,target=/usr/local/cargo/registry \
    --mount=type=cache,id=reef-central-target,target=/src/reef/central/target \
    cd central \
    && env -u RUSTFLAGS -u CARGO_ENCODED_RUSTFLAGS -u CARGO_BUILD_RUSTFLAGS -u CARGO_TARGET_DIR \
        CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS="-C target-cpu=${REEF_CPU} -C target-feature=+aes,+sse2" \
        cargo "+$(cat /src/pins/nightly)" build --release --locked \
            -p reef-service --features embedded --bin reef-serve \
    && install -D -m 0755 target/release/reef-serve /out/bin/reef-serve
# reef-app's server and its browser client through dx, `--release` before `@server` so both are
# release builds; dx takes no --locked, so a lockfile it moved fails the build, as in reefadm.
# The server, then the client, never at once: reef_service's release build alone peaks at
# 9 GiB, 12 with reef_app's, and a 16 GiB runner building the client beside them stalled
RUN --mount=type=cache,id=reef-cargo-registry,target=/usr/local/cargo/registry \
    --mount=type=cache,id=reef-central-target,target=/src/reef/central/target \
    cp central/Cargo.lock /tmp/Cargo.lock.committed \
    && cd central/reef-app \
    && env -u RUSTFLAGS -u CARGO_ENCODED_RUSTFLAGS -u CARGO_BUILD_RUSTFLAGS -u CARGO_TARGET_DIR \
        CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS="-C target-cpu=${REEF_CPU} -C target-feature=+aes,+sse2" \
        RUSTUP_TOOLCHAIN="$(cat /src/pins/nightly)" \
        dx build --force-sequential --release @server --platform server --features embedded \
    && if ! cmp -s ../Cargo.lock /tmp/Cargo.lock.committed; then \
        echo "dx changed central/Cargo.lock, so its build isn't the commit's: the pins in" \
            "central/sources.toml are out of step with it" >&2; \
        exit 1; \
    fi \
    && mkdir -p /out/app \
    && cp -r ../target/dx/reef-app/release/web/. /out/app/
# the CPU features the server was compiled for, and its schema, in the build's log
RUN /out/bin/reef-serve version --json

# The image: the release under /opt/reef, the `reef` account, and its home as the one volume
FROM ${UBUNTU} AS runtime
ENV DEBIAN_FRONTEND=noninteractive
# git for remote projects' clones, ssh for their ssh URLs, and tini to reap what git leaves
RUN apt-get update -q \
    && apt-get install -q -y --no-install-recommends ca-certificates git openssh-client tini \
    && rm -rf /var/lib/apt/lists/*
# the account that owns the data, at fixed ids so a volume's owner is the same in every image
RUN groupadd --system --gid 10001 reef \
    && useradd --system --uid 10001 --gid reef --home-dir /var/lib/reef --no-create-home \
        --shell /usr/sbin/nologin reef \
    && install -d -o reef -g reef -m 0750 /var/lib/reef
# bin/reef, bin/reef-serve, app/server and app/public: the server hands its users the reef two
# directories above itself, and serves the public/ beside itself
COPY --from=build /out /opt/reef
COPY deploy/docker/config.toml /etc/reef/config.toml
COPY --chmod=0755 deploy/docker/reef-run /usr/local/bin/reef-run
RUN ln -s /opt/reef/bin/reef /opt/reef/bin/reef-serve /usr/local/bin/
ENV REEF_CONFIG=/etc/reef/config.toml \
    HOME=/var/lib/reef
VOLUME /var/lib/reef
EXPOSE 12443
ENTRYPOINT ["/usr/bin/tini", "--", "/usr/local/bin/reef-run"]
CMD ["/opt/reef/app/server"]
