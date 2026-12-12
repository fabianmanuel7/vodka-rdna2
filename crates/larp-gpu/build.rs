//! Compiles D3D12 Memory Allocator and the layer's two C functions over it (`d3d12ma/`), for
//! `src/texheap.rs`. Only a Windows target has D3D12.

/// Compile this fork's GPL solar count pass, not the external VODKA shader pack.
/// The official packaging script always supplies DXC. A plain development
/// build without DXC retains the original external shader, not stale output.
fn solar_count() {
    use std::{env, fs, path::PathBuf, process::Command};

    const SOURCE: &str = "solar/eae3498e6553afa8.compute.hlsl";
    println!("cargo:rerun-if-changed={SOURCE}");
    println!("cargo:rerun-if-env-changed=DXC");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("solar-count.dxil");
    let Some(dxc) = env::var_os("DXC").filter(|p| !p.is_empty()) else {
        fs::write(out, []).expect("clear any old solar-count DXIL");
        println!("cargo:warning=DXC not set; keeping VODKA's stock solar shader");
        return;
    };
    let status = Command::new(&dxc)
        .args(["-T", "cs_6_6", "-E", "main", "-O3", "-WX", "-Fo"])
        .arg(&out)
        .arg(SOURCE)
        .status()
        .expect("run DXC to compile solar-count");
    assert!(status.success(), "failed to compile solar-count");
    let dump = Command::new(&dxc).arg("-dumpbin").arg(&out).output().expect("check solar-count DXIL");
    let ir = String::from_utf8_lossy(&dump.stdout);
    assert!(
        dump.status.success() && ir.contains("@dx.op.rawBufferStore") && !ir.contains("@dx.op.wave"),
        "invalid solar-count DXIL or unexpected wave operation"
    );
}

fn main() {
    solar_count();
    println!("cargo:rerun-if-changed=d3d12ma");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    cc::Build::new()
        .cpp(true)
        .std("c++17")
        // Avoid MSVC 17.10+ constexpr std::mutex ABI break (0xc0000005 in MSVCP140.dll!_Mtx_lock
        // on machines with Visual C++ Redistributable < 14.40).
        .define("_DISABLE_CONSTEXPR_MUTEX_CONSTRUCTOR", None)
        .include("d3d12ma")
        .file("d3d12ma/D3D12MemAlloc.cpp")
        .file("d3d12ma/shim.cpp")
        .warnings(false)
        .compile("larp_d3d12ma");
}
