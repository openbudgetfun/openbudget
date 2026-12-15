# R8 rules for this app's own code. leptoskit writes the rules its native library needs
# to .leptoskit/android/proguard-rules.pro on every build.

# LiteRT-LM's JNI library resolves its Kotlin classes and callback methods by name.
-keep class com.google.ai.edge.litertlm.** { *; }
