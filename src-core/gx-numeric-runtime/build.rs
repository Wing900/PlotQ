//! Compile the isolated libm/FENV boundary with strict floating evaluation.
fn main() {
    println!("cargo:rerun-if-changed=native/math.c");
    println!("cargo:rerun-if-changed=native/scope.h");
    println!("cargo:rerun-if-changed=native/numpy_log_fma.h");
    let mut build = cc::Build::new();
    build.file("native/math.c");
    println!("cargo:rerun-if-changed=native/complex.c");
    println!("cargo:rerun-if-changed=native/complex_source.h");
    build.file("native/complex.c");
    println!("cargo:rerun-if-changed=native/complex_power.c");
    build.file("native/complex_power.c");
    println!("cargo:rerun-if-changed=native/object_status.c");
    build.file("native/object_status.c");
    println!("cargo:rerun-if-changed=native/scoped_kernel.c");
    build.file("native/scoped_kernel.c");
    println!("cargo:rerun-if-changed=native/test_environment.c");
    if std::env::var_os("CARGO_FEATURE_TEST_HOOKS").is_some() {
        build.file("native/test_environment.c");
    }
    if build.get_compiler().is_like_msvc() {
        build.flag("/fp:strict").flag("/Oi-");
    } else {
        build
            .flag("-std=c11")
            .flag("-frounding-math")
            .flag("-fno-fast-math")
            .flag("-fno-builtin")
            .flag_if_supported("-fno-tree-vectorize")
            .flag_if_supported("-fno-vectorize");
        println!("cargo:rustc-link-lib=m");
    }
    build.compile("gx_numeric_runtime");
}
