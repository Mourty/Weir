# weir-rnnoise

RNNoise 0.2, Xiph's speech noise suppressor, built into Weir from its C
source. It is Weir's "RNNoise 2024" suppressor; the 2017 one is the pure
Rust `nnnoiseless`, which cannot load this version's network.

`rnnoise-0.2/` holds files from Xiph's 0.2 release, unchanged:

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

`build.rs` compiles the same files RNNoise's own `Makefile.am` does, with
the settings of `./configure --enable-x86-rtcd` (which RNNoise's README
recommends): on x86 the network uses SSE4.1 or AVX2 when the processor has
them, chosen at run time.

To update: unpack a newer release over `rnnoise-0.2/` (renamed), compare
the file list with `Makefile.am`'s `RNNOISE_SOURCES` and update `build.rs`,
and check that the frame size and the delay the engine's tests expect still
hold (`cargo test -p weir-engine denoise`).

RNNoise is under the BSD 3-clause license in `rnnoise-0.2/COPYING`, which
Weir installs as `RNNoise-BSD-3-Clause.txt` beside its own license.
