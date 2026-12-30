//! Compiles the vendored Intel library with the same options as native/CMakeLists.txt.

use std::path::{Path, PathBuf};
use std::{env, fs};

const FLOAT128_SOURCES: &[&str] = &[
    "dpml_ux_bid.c",
    "dpml_ux_bessel.c",
    "dpml_ux_cbrt.c",
    "dpml_ux_erf.c",
    "dpml_ux_exp.c",
    "dpml_ux_int.c",
    "dpml_ux_inv_hyper.c",
    "dpml_ux_inv_trig.c",
    "dpml_ux_lgamma.c",
    "dpml_ux_log.c",
    "dpml_ux_mod.c",
    "dpml_ux_powi.c",
    "dpml_ux_pow.c",
    "dpml_ux_sqrt.c",
    "dpml_ux_trig.c",
    "dpml_ux_ops.c",
    "dpml_ux_ops_64.c",
    "dpml_four_over_pi.c",
    "dpml_exception.c",
    "sqrt_tab_t.c",
];

fn main() {
    let library = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap())
        .join("../../native/src/thirdparty/IntelRDFPMathLib20U2/LIBRARY");
    println!("cargo:rerun-if-changed={}", library.display());

    let mut sources: Vec<PathBuf> = fs::read_dir(library.join("src"))
        .expect("the Intel library sources are missing")
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|e| e == "c"))
        .collect();
    sources.sort();
    sources.extend(
        FLOAT128_SOURCES
            .iter()
            .map(|name| library.join("float128").join(name)),
    );

    let mut build = cc::Build::new();
    build
        .files(sources)
        .include(library.join("src"))
        .define("USE_COMPILER_F128_TYPE", "0")
        .define("USE_COMPILER_F80_TYPE", "0")
        .define("USE_NATIVE_QUAD_TYPE", "0")
        .define("efi2", None)
        .define("DECIMAL_CALL_BY_REFERENCE", "0")
        // Both globals are thread-local, and the rounding mode is never changed from "to nearest".
        .define("DECIMAL_GLOBAL_ROUNDING", "1")
        .define("DECIMAL_GLOBAL_EXCEPTION_FLAGS", "1")
        .warnings(false)
        .flag_if_supported("-w")
        .opt_level(3);
    match env::var("CARGO_CFG_TARGET_OS").unwrap().as_str() {
        "windows" => build.define("WINDOWS", None).define("winnt", None),
        "macos" | "ios" => build
            .define("APPLE", None)
            .define("MINIMAL_SILENT_MODE_EXCEPTION_HANDLER", None),
        _ => build.define("LINUX", None).define("linux", None),
    };
    build.compile("deltix_dfp_bid");
}
