buildscript {
    repositories { mavenCentral() }
    dependencies {
        // LiteRT-LM's Kotlin API is compiled with Kotlin 2.4 metadata.
        classpath("org.jetbrains.kotlin:kotlin-gradle-plugin:2.4.0")
    }
}

plugins {
    id("com.android.application") version "9.1.1" apply false
    // Applied by the app module only when leptoskit's generated
    // configuration lists it, which happens when [native.android] push
    // opts the app into push enrollment.
    id("com.google.gms.google-services") version "4.6.0" apply false
}
