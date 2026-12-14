# weir-rnnoise

RNNoise 0.2, Xiph's speech noise suppressor, built into Weir from its C
source. It is Weir's "RNNoise 2024" suppressor; the 2017 one is the pure
Rust `nnnoiseless`, which cannot load this version's network.

`rnnoise-0.2/` holds files from Xiph's 0.2 release, with one fix from
Xiph's git applied (below):

* the release file `rnnoise-0.2.tar.gz` from
  <https://github.com/xiph/rnnoise/releases/tag/v0.2>, SHA-256
  `90fce4b00b9ff24c08dbfe31b82ffd43bae383d85c5535676d28b0a2b11c0d37`;
* its `COPYING`, `AUTHORS`, `README`, `include/` and `src/`, leaving out
  `src/dump_features.c` and `src/write_weights.c` (tools for training)
  and the autotools files.

The release file is the one to take, not the git tag: the trained network,
`src/rnnoise_data.c` and `src/rnnoise_data.h`, is too large for RNNoise's
git repository, and its autotools build downloads it. The release file
carries it, so Weir builds without going online. Every other file is the
same as at the tag `v0.2`.

The fix is Xiph's commit `372f7b4` ("Fix compilation errors", their
GitHub issue #222), made the day the release came out but not in it:
the release's ARM code includes an `os_support.h` that RNNoise does not
have, so it builds only on x86. `patches/` holds that commit as Xiph
wrote it; it applies to the release with
`git apply -p1 --directory=crates/rnnoise/rnnoise-0.2 PATCH` from the
repository's top. It changes no maths: it swaps a missing macro for
RNNoise's own and fixes includes.

`build.rs` compiles the same files RNNoise's own `Makefile.am` does, with
the settings of `./configure --enable-x86-rtcd` (which RNNoise's README
recommends): on x86 the network uses SSE4.1 or AVX2 when the processor has
them, chosen at run time.

To update: unpack a newer release over `rnnoise-0.2/` (renamed), drop
the patches a newer release already has, compare
the file list with `Makefile.am`'s `RNNOISE_SOURCES` and update `build.rs`,
and check that the frame size and the delay the engine's tests expect still
hold (`cargo test -p weir-engine denoise`). Build it for ARM too: x86
never compiles the ARM code. Here that can be done with a cross compiler
and qemu, as in CONTRIBUTING.md.

RNNoise is under the BSD 3-clause license in `rnnoise-0.2/COPYING`, which
Weir installs as `RNNoise-BSD-3-Clause.txt` beside its own license.
