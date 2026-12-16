plugins {
    id("com.android.library")
    id("org.jetbrains.kotlin.android")
}

android {
    // Levels match the app module (gen/android/app/build.gradle.kts): a library
    // compiled below the app's compileSdk is fine, one above it is not.
    namespace = "com.darkshadow.resonance.mediasession"
    compileSdk = 36

    defaultConfig {
        minSdk = 26
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_1_8
        targetCompatibility = JavaVersion.VERSION_1_8
    }
    kotlinOptions {
        jvmTarget = "1.8"
    }
}

dependencies {
    implementation(project(":tauri-android"))
    // The session layer only — it brings media3-common transitively, and the player
    // inside the session is our engine, not ExoPlayer (ADR-0006). Apache-2.0, which is
    // what "F-Droid first" requires.
    implementation("androidx.media3:media3-session:1.4.1")
    implementation("androidx.media3:media3-common:1.4.1")
}
