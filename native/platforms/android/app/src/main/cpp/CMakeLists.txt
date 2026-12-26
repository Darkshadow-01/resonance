cmake_minimum_required(VERSION 3.22.1)
project(resonance_audio_bridge LANGUAGES CXX)

find_package(oboe REQUIRED CONFIG)

# Shared library built from Rust via `cargo-ndk` into src/main/jniLibs/<abi>/libresonance_ffi.so
set(RUST_LIB_PATH "${CMAKE_CURRENT_SOURCE_DIR}/../jniLibs/${ANDROID_ABI}/libresonance_ffi.so")
set(RUST_INCLUDE_DIR "${CMAKE_CURRENT_SOURCE_DIR}/../../../../../../crates/resonance-ffi/include")

add_library(resonance_ffi SHARED IMPORTED)
set_target_properties(resonance_ffi PROPERTIES IMPORTED_LOCATION "${RUST_LIB_PATH}")

add_library(resonance_audio_bridge SHARED
    oboe_bridge.cpp
)

target_include_directories(resonance_audio_bridge PRIVATE
    "${RUST_INCLUDE_DIR}"
)

target_compile_definitions(resonance_audio_bridge PRIVATE
    RESONANCE_WITH_OBOE=1
)

target_link_libraries(resonance_audio_bridge
    oboe::oboe
    resonance_ffi
    log
)
