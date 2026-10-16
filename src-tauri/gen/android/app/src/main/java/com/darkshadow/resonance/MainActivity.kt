package com.darkshadow.resonance

import android.content.Context
import android.os.Bundle
import androidx.activity.enableEdgeToEdge

class MainActivity : TauriActivity() {
  /**
   * Registers the NDK context cpal's oboe backend needs before it can open an audio
   * device. The JVM resolves this by name, so it has to match
   * `Java_com_darkshadow_resonance_MainActivity_initAndroidContext` in the
   * `resonance-android-context` crate; see ADR-0005 item 80.
   */
  private external fun initAndroidContext(context: Context)

  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
    // After `super`, because that is what loads `resonance_lib` — the generated
    // `Rust` object initialises inside it, and `WryActivity.onCreate` is already
    // calling into it by the time this returns. The application context, not
    // `this`: the registration outlives this activity, and the Rust side records it
    // exactly once, so a rotation must not be asked to register anything again.
    initAndroidContext(applicationContext)
  }
}
