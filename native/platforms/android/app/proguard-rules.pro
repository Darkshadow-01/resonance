-keep class com.sun.jna.** { *; }
-keepclassmembers class * extends com.sun.jna.Structure { *; }
-keep class uniffi.** { *; }
-keep class com.darkshadow.resonance.generated.** { *; }
-keep class com.darkshadow.resonance.audio.ResonanceAudioNative { *; }
# JNA references desktop AWT helpers that do not exist on Android.
-dontwarn java.awt.**
