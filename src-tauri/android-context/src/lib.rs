//! The Android JNI boundary — the only `unsafe` code in the binary.
//!
//! **Why it exists.** cpal's Android backend is oboe, and opening a device needs
//! the NDK context: cpal asks `ndk_context::android_context()` for the `JavaVM`
//! (`cpal-0.15.3/src/host/oboe/android_media.rs`) and oboe's Java interface asks
//! again for the `Context`, which it hands to `getSystemService`, `getProperty`,
//! `getPackageManager` and `getDevices`
//! (`oboe-0.6.1/src/java_interface/utils.rs`). Nothing initialised it: no crate in
//! the dependency tree calls `initialize_android_context`, and Tauri's Rust side
//! does no JNI of its own (its Android glue is generated Kotlin calling wry's
//! `Java_…_Rust_*` externs). The engine therefore could not open a device on
//! Android at all — `Engine::start`'s thread panicked with "android context was
//! not initialized" and the caller saw an engine error (ADR-0005 item 80).
//!
//! **Why this is a crate and not a module.** Registering the context is `unsafe`:
//! it stores two raw pointers that must stay valid for the process. The app crate
//! sets `unsafe_code = "forbid"` — a deliberate 19c decision, taken to give up the
//! ring buffer's zero-copy path rather than the guarantee — and `forbid` cannot be
//! relaxed by an inner `allow`. Moving the boundary into its own crate is the only
//! way to keep both, and it leaves the compiler enforcing which side of the line a
//! future author is standing on. **Every `unsafe` in the binary is in this crate.**
//!
//! **The contract, and who keeps it.** The JVM calls
//! [`Java_com_darkshadow_resonance_MainActivity_initAndroidContext`] from
//! `MainActivity.onCreate` with the *application* context rather than the activity:
//! the registration outlives the activity, and a registration that cannot be undone
//! must not point at something a rotation can destroy. Calls after the first do
//! nothing.
//!
//! **Nothing here is `cfg`-gated to Android, and that is on purpose.** The crate is
//! built only for Android, but the host toolchain still compiles and lints it as a
//! workspace member — which is the only thing that type-checks this JNI code short
//! of a device build, and a `cfg` would hide exactly the code worth checking.

#![deny(unsafe_op_in_unsafe_fn)]

use std::sync::atomic::{AtomicBool, Ordering};

use jni::{objects::JObject, JNIEnv};

/// Whether the NDK context has been registered. See [`claim`].
static INITIALISED: AtomicBool = AtomicBool::new(false);

/// `true` the first time it is called, `false` every time after.
///
/// `ndk_context::initialize_android_context` **asserts** it is called once
/// (`assert!(previous.is_none())`), and an assertion failing inside a JNI call
/// aborts the process rather than unwinding into Java. Android can call `onCreate`
/// more than once — a recreated activity — so this guard is required, not
/// defensive. Later calls are dropped rather than reported: they would register
/// the same application context.
fn claim(initialised: &AtomicBool) -> bool {
    !initialised.swap(true, Ordering::SeqCst)
}

/// `MainActivity.initAndroidContext(applicationContext)`.
///
/// The symbol name is the JNI mangling of that Kotlin declaration, so the two are
/// renamed together. Nothing links them at compile time — the build is what proves
/// they match: `llvm-nm -D` on the packaged `libresonance_lib.so` shows this exact
/// name, and a mismatch would be an `UnsatisfiedLinkError` the moment `onCreate`
/// ran.
#[no_mangle]
pub extern "system" fn Java_com_darkshadow_resonance_MainActivity_initAndroidContext<'local>(
    env: JNIEnv<'local>,
    _this: JObject<'local>,
    context: JObject<'local>,
) {
    if !claim(&INITIALISED) {
        return;
    }
    // SAFETY: `env` and `context` are the two arguments the JVM passed to this
    // entry point, which is the only way `install` may be reached.
    unsafe { install(&env, &context) };
}

/// Hands the `JavaVM` and a pinned `Context` to `ndk_context`.
///
/// Failures are printed and swallowed rather than raised: this runs inside a JNI
/// call, where a Rust panic aborts the process instead of unwinding into Java.
/// Swallowing degrades to the pre-registration behaviour — the engine fails to open
/// a device with a clear error — rather than taking the app down.
///
/// # Safety
///
/// The caller must pass the `env` and `context` the JVM handed to the entry point
/// above.
unsafe fn install(env: &JNIEnv<'_>, context: &JObject<'_>) {
    let Ok(vm) = env.get_java_vm() else {
        eprintln!(
            "resonance: no JavaVM for the NDK context; the audio engine cannot open a device"
        );
        return;
    };
    let Ok(global) = env.new_global_ref(context) else {
        eprintln!(
            "resonance: could not pin the Android context; the audio engine cannot open a device"
        );
        return;
    };
    // `ndk_context` stores bare pointers, so nothing may drop this reference — it is
    // the only thing keeping the jobject alive. The application context lives as long
    // as the process, so forgetting it leaks nothing.
    let context = global.as_obj().as_raw();
    std::mem::forget(global);
    // SAFETY: `vm` is the JVM's own handle and `context` is the leaked global
    // reference above; both outlive the process, which is what the callee assumes.
    unsafe {
        ndk_context::initialize_android_context(vm.get_java_vm_pointer().cast(), context.cast());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_first_registration_is_claimed() {
        let initialised = AtomicBool::new(false);
        assert!(claim(&initialised));
        assert!(!claim(&initialised));
        assert!(!claim(&initialised));
    }
}
