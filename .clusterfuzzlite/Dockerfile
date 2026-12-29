# The image ClusterFuzzLite builds the decoder's fuzz target in, with build.sh.
FROM gcr.io/oss-fuzz-base/base-builder-rust:v1@sha256:51f55e3806c7f4d44e012d9bf054662428f58e68cfbf83c8d819cdef57fe08bd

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
