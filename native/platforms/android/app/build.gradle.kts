plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("org.jetbrains.kotlin.plugin.compose")
}

val generatedJniLibsDir = layout.buildDirectory.dir("generated/jniLibs")
val generatedUniffiKotlinDir = layout.buildDirectory.dir("generated/uniffi")

android {
    namespace = "com.darkshadow.resonance"
    compileSdk = 35
    ndkVersion = "27.1.12297006"

    defaultConfig {
        applicationId = "com.darkshadow.resonance"
        minSdk = 26
        targetSdk = 35
        versionCode = 1
        versionName = "0.1.0"
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"

        ndk {
            abiFilters += listOf("arm64-v8a", "x86_64")
        }

        externalNativeBuild {
            cmake {
                cppFlags += listOf("-std=c++20", "-O3", "-fvisibility=hidden")
                arguments += listOf(
                    "-DANDROID_STL=c++_shared",
                    "-DRESONANCE_FFI_LIBS_DIR=${generatedJniLibsDir.get().asFile.absolutePath}",
                )
            }
        }
    }

    buildTypes {
        getByName("release") {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(
                getDefaultProguardFile("proguard-android-optimize.txt"),
                "proguard-rules.pro"
            )
        }
    }

    buildFeatures {
        compose = true
        prefab = true
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    kotlinOptions {
        jvmTarget = "17"
    }

    externalNativeBuild {
        cmake {
            path = file("src/main/cpp/CMakeLists.txt")
            version = "3.22.1"
        }
    }

    packaging {
        jniLibs {
            useLegacyPackaging = false
        }
    }

    sourceSets {
        getByName("main") {
            jniLibs.srcDir(generatedJniLibsDir)
            java.srcDir(generatedUniffiKotlinDir)
        }
    }
}

val nativeRoot = rootProject.projectDir.parentFile.parentFile
val buildNativeCore by tasks.registering(Exec::class) {
    group = "build"
    description = "Build resonance-ffi Android shared libraries and Kotlin UniFFI bindings"
    workingDir = nativeRoot
    commandLine("bash", "scripts/build_android.sh")
    inputs.files(
        fileTree(nativeRoot.resolve("crates")) {
            include("**/Cargo.toml", "**/*.rs", "**/*.udl")
            exclude("**/target/**")
        },
        nativeRoot.resolve("Cargo.toml"),
        nativeRoot.resolve("Cargo.lock"),
        nativeRoot.resolve("scripts/build_android.sh"),
        nativeRoot.resolve("scripts/verify_uniffi_symbols.sh"),
    )
    outputs.dirs(generatedJniLibsDir, generatedUniffiKotlinDir)
}
tasks.named("preBuild") {
    dependsOn(buildNativeCore)
}

dependencies {
    val composeBom = platform("androidx.compose:compose-bom:2024.12.01")
    implementation(composeBom)
    androidTestImplementation(composeBom)
    debugImplementation(composeBom)
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.material3:material3")
    implementation("androidx.compose.material:material-icons-core")
    implementation("androidx.compose.ui:ui-tooling-preview")
    implementation("androidx.activity:activity-compose:1.9.3")
    implementation("androidx.lifecycle:lifecycle-runtime-compose:2.8.7")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.9.0")

    // Native audio output (Oboe Prefab) + Media3 session layer (NO ExoPlayer decoder stack)
    implementation("com.google.oboe:oboe:1.9.3")
    implementation("androidx.media3:media3-session:1.5.1")
    implementation("androidx.media3:media3-common:1.5.1")

    // Hardware-accelerated downsampled cover art + background outbox/downloads
    implementation("io.coil-kt.coil3:coil-compose:3.0.4")
    implementation("androidx.work:work-runtime-ktx:2.10.0")

    // UniFFI runtime dependency (JNA AAR)
    implementation("net.java.dev.jna:jna:5.15.0@aar")

    androidTestImplementation("androidx.test.ext:junit:1.3.0")
    androidTestImplementation("androidx.test:runner:1.7.0")
    androidTestImplementation("androidx.test:core:1.7.0")
    androidTestImplementation("androidx.compose.ui:ui-test-junit4")
    debugImplementation("androidx.compose.ui:ui-test-manifest")
}
