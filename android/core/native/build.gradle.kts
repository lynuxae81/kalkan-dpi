import org.gradle.internal.os.OperatingSystem

plugins {
    alias(libs.plugins.android.library)
    alias(libs.plugins.kotlin.android)
}

android {
    namespace = "io.kalkan.dpi.core"
    compileSdk = 34
    ndkVersion = "25.1.8937393"

    defaultConfig {
        minSdk = 26
        consumerProguardFiles("consumer-rules.pro")
        ndk { abiFilters += listOf("arm64-v8a", "armeabi-v7a") }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    kotlinOptions { jvmTarget = "17" }
}

// ---- Rust core (dpi-core + dpi-android-jni) built with cargo-ndk into src/main/jniLibs ----
val rustDir = rootProject.file("../rust")
val jniLibsDir = file("src/main/jniLibs")
val skipRust = providers.gradleProperty("kalkan.skipRust").map { it.toBoolean() }.getOrElse(false)
val cargo: String = System.getenv("CARGO")
    ?: "${System.getProperty("user.home")}/.cargo/bin/cargo" + if (OperatingSystem.current().isWindows) ".exe" else ""

val cargoNdkBuild by tasks.registering(Exec::class) {
    group = "rust"
    description = "Builds libkalkan.so for arm64-v8a and armeabi-v7a with cargo-ndk"
    workingDir = rustDir
    inputs.dir(rustDir.resolve("dpi-core/src"))
    inputs.dir(rustDir.resolve("dpi-android-jni/src"))
    inputs.files(rustDir.resolve("Cargo.toml"), rustDir.resolve("dpi-core/Cargo.toml"), rustDir.resolve("dpi-android-jni/Cargo.toml"))
    outputs.dir(jniLibsDir)
    environment("ANDROID_NDK_HOME", android.ndkDirectory.absolutePath)
    commandLine(
        cargo, "ndk",
        "-t", "arm64-v8a", "-t", "armeabi-v7a",
        "-P", "26",
        "-o", jniLibsDir.absolutePath,
        "build", "--release", "-p", "dpi-android-jni",
    )
    onlyIf { !skipRust }
}

tasks.named("preBuild") { dependsOn(cargoNdkBuild) }
