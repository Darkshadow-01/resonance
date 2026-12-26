cmake_minimum_required(VERSION 3.22.1)
project(resonance_audio_bridge LANGUAGES CXX)

find_package(oboe REQUIRED CONFIG)

set(RESONANCE_FFI_LIBS_DIR "${CMAKE_CURRENT_SOURCE_DIR}/../../../build/generated/jniLibs"
    CACHE PATH "Directory containing <abi>/libresonance_ffi.so")
set(RUST_LIB_PATH "${RESONANCE_FFI_LIBS_DIR}/${ANDROID_ABI}/libresonance_ffi.so")
if(NOT EXISTS "${RUST_LIB_PATH}")
    message(FATAL_ERROR "Missing ${RUST_LIB_PATH}. Run native/scripts/build_android.sh or ./gradlew assembleDebug from native/platforms/android.")
endif()
set(RUST_INCLUDE_DIR "${CMAKE_CURRENT_SOURCE_DIR}/../../../../../../crates/resonance-ffi/include")

add_library(resonance_audio_bridge SHARED
    oboe_bridge.cpp
)

target_include_directories(resonance_audio_bridge PRIVATE
    "${RUST_INCLUDE_DIR}"
)

target_compile_definitions(resonance_audio_bridge PRIVATE
    RESONANCE_WITH_OBOE=1
)

# Link by soname (`-l:`), not by absolute host path, so Android's linker resolves
# libresonance_ffi.so from the APK lib directory at runtime.
target_link_directories(resonance_audio_bridge PRIVATE
    "${RESONANCE_FFI_LIBS_DIR}/${ANDROID_ABI}"
)

target_link_libraries(resonance_audio_bridge
    oboe::oboe
    "-l:libresonance_ffi.so"
    log
)
