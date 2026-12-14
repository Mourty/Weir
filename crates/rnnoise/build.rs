//! Builds RNNoise 0.2 from the C source in `rnnoise-0.2/`, unchanged from
//! Xiph's release (see README.md), with the files and settings its own
//! Makefile uses.

use std::env;

const SOURCES: &[&str] = &[
    "denoise.c",
    "rnn.c",
    "pitch.c",
    "kiss_fft.c",
    "celt_lpc.c",
    "nnet.c",
    "nnet_default.c",
    "parse_lpcnet_weights.c",
    "rnnoise_data.c",
    "rnnoise_tables.c",
];

fn main() {
    let dir = "rnnoise-0.2";
    println!("cargo:rerun-if-changed={dir}");
    println!("cargo:rerun-if-changed=build.rs");
    let x86 = env::var("CARGO_CFG_TARGET_ARCH").is_ok_and(|a| a == "x86_64" || a == "x86");

    let mut base = cc::Build::new();
    base.include(format!("{dir}/include"))
        .include(format!("{dir}/src"))
        .define("RNNOISE_BUILD", None)
        // configure's default: the network runs in its fixed-point form.
        .define("DISABLE_DEBUG_FLOAT", "1")
        .warnings(false);
    if x86 {
        // configure's --enable-x86-rtcd, which RNNoise's README recommends:
        // the network picks SSE4.1 or AVX2 when the processor has them, and
        // Weir still runs on one that has neither.
        base.define("RNN_ENABLE_X86_RTCD", "1")
            .define("CPU_INFO_BY_ASM", "1");
    }

    let mut lib = base.clone();
    for f in SOURCES {
        lib.file(format!("{dir}/src/{f}"));
    }
    if x86 {
        lib.file(format!("{dir}/src/x86/x86_dnn_map.c"))
            .file(format!("{dir}/src/x86/x86cpu.c"));
        // Each of these is built for its own instruction set, and only
        // called once the processor is known to have it.
        let mut sse = base.clone();
        sse.file(format!("{dir}/src/x86/nnet_sse4_1.c"))
            .flag("-msse4.1");
        sse.compile("rnnoise_sse4_1");
        let mut avx = base.clone();
        avx.file(format!("{dir}/src/x86/nnet_avx2.c"))
            .flag("-mavx")
            .flag("-mfma")
            .flag("-mavx2");
        avx.compile("rnnoise_avx2");
    }
    lib.compile("rnnoise");
    // libm, for the C maths functions.
    println!("cargo:rustc-link-lib=m");
}
