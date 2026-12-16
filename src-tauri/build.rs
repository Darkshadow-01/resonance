use std::path::{Path, PathBuf};

fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("android") {
        link_android_cxx_runtime();
    }
    tauri_build::build()
}

/// Give the Android `.so` its own C++ runtime — **without** an `-L`.
///
/// cpal's Android backend is oboe, and `oboe-sys` compiles oboe from source with
/// `cc`, calling `cpp_link_stdlib("c++_static")` — which emits `-lc++_static` and
/// nothing else. The NDK keeps the ABI half of the runtime in a *separate*
/// archive, so the shared-library link (which is allowed to leave symbols
/// undefined) succeeded while `libresonance_lib.so` carried 22 undefined `_Z*`
/// symbols — `_Znwm`, `_ZdlPv`, `_Znam`, `_ZdaPv`, `__cxa_throw`,
/// `_ZSt9terminatev`, the `std::logic_error`/`length_error`/`out_of_range`/
/// `runtime_error` vtables and typeinfos, and the three `__cxxabiv1`
/// `class_type_info` vtables — under `BIND_NOW`. Measured: all 22 live in the
/// NDK's `libc++abi.a` and **none** in `libc++_static.a`.
///
/// The archives are passed as raw **cdylib link args**, not as `-l` libraries,
/// and that distinction is the whole point. An `-l` library makes rustc bundle
/// the archive into the `staticlib` output too, and rustc's archive step
/// searches only `-L` paths — so it needs `-L <ndk sysroot lib dir>` added, and
/// that `-L` is then handed to the **cdylib** link as well, where it comes
/// before clang's own stub directory. The NDK splits the two halves of libc
/// across directories: `sysroot/usr/lib/<triple>/` holds the *static* archives
/// (`libc.a`, `libm.a`, `libdl.a`, and the libc++ ones) while the *stub* shared
/// libraries (`libc.so`, `libm.so`, `libdl.so`) live in the per-API
/// subdirectories beside it. A root-level `-L` therefore turned `-lc` into
/// `libc.a` — measured: the `.so` went from `U getauxval` to defining its own
/// `getauxval` copy, which dereferences bionic's `__libc_auxv`, a pointer only
/// the real linker initialises. That copy crashed the app on the device at
/// launch, with a `SIGSEGV` at `getauxval+28` — the measurement that turned this
/// from a symbol-count check into a device requirement. Raw link args cannot do
/// this: they affect only the link this crate performs, so no `-L` is passed and
/// `-lc` still finds the stub. The order matters too — libc++ references
/// libc++abi, never the reverse.
///
/// rustc hides the static archives' symbols from the dynamic table (measured: 0
/// exported `_Z*`), so this cannot interpose on the platform's private libc++.
/// Refusing to guess: if the NDK cannot be located the build stops, because a
/// silent miss ships exactly the 22 undefined symbols this exists to remove.
fn link_android_cxx_runtime() {
    let Some(dir) = ndk_cxx_lib_dir() else {
        eprintln!(
            "error: could not locate the NDK's libc++ archives. Set NDK_HOME \
             (or ANDROID_NDK_HOME/ANDROID_NDK_ROOT) to the NDK that has \
             toolchains/llvm/prebuilt/*/sysroot/usr/lib/<target>/libc++abi.a."
        );
        std::process::exit(1);
    };
    for archive in ["libc++_static.a", "libc++abi.a"] {
        println!(
            "cargo:rustc-link-arg-cdylib={}",
            dir.join(archive).display()
        );
    }
}

/// `<prebuilt>/<host>/sysroot/usr/lib/<target>`, where `<prebuilt>` is the
/// NDK's `toolchains/llvm/prebuilt`, found via the NDK root the Tauri Android
/// build already requires or failing that from the target's configured linker.
fn ndk_cxx_lib_dir() -> Option<PathBuf> {
    let target = std::env::var("TARGET").ok()?;
    let prebuilt = ["NDK_HOME", "ANDROID_NDK_HOME", "ANDROID_NDK_ROOT"]
        .iter()
        .find_map(std::env::var_os)
        .map(|ndk| PathBuf::from(ndk).join("toolchains/llvm/prebuilt"))
        .or_else(|| prebuilt_from_linker(&target))?;
    std::fs::read_dir(prebuilt)
        .ok()?
        .filter_map(Result::ok)
        .map(|host| host.path().join("sysroot/usr/lib").join(&target))
        .find(|dir| dir.join("libc++abi.a").is_file())
}

/// `CARGO_TARGET_<TRIPLE>_LINKER` is
/// `…/toolchains/llvm/prebuilt/<host>/bin/<triple><api>-clang`, so it is the
/// compiler's **second** parent — the `bin` directory is the first — that is
/// that same `prebuilt` directory.
fn prebuilt_from_linker(target: &str) -> Option<PathBuf> {
    let key = format!(
        "CARGO_TARGET_{}_LINKER",
        target.to_uppercase().replace('-', "_")
    );
    let linker = std::env::var_os(key)?;
    Path::new(&linker).parent()?.parent().map(Path::to_path_buf)
}
