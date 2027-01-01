# The image ClusterFuzzLite builds the decoder's fuzz target in, with build.sh.
FROM gcr.io/oss-fuzz-base/base-builder-rust:v1@sha256:7fdc970718a07947e79c44590bd26503ed46eb7c691fbef0214f7a9278c1d089

# What a build against the FFmpeg libraries needs: bindgen loads libclang to read the C headers,
# and pkg-config finds the libraries.
RUN apt-get update \
 && apt-get install --yes --no-install-recommends libclang-dev pkg-config \
 && rm -rf /var/lib/apt/lists/*

COPY . $SRC/seizurecheck
WORKDIR $SRC/seizurecheck

# The Rust of the image is older than the one in rust-toolchain.toml, which the code needs.
RUN env --unset=RUSTUP_TOOLCHAIN rustup toolchain install

COPY .clusterfuzzlite/build.sh $SRC/build.sh
