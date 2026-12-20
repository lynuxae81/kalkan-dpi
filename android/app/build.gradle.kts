plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.android)
    alias(libs.plugins.kotlin.compose)
    alias(libs.plugins.kotlin.serialization)
}

fun signingValue(envName: String, propName: String): String? =
    System.getenv(envName)?.takeIf { it.isNotBlank() }
        ?: (project.findProperty(propName) as String?)?.takeIf { it.isNotBlank() }

// Release key: from environment variables (GitHub Actions) or ~/.gradle/gradle.properties (local).
// Never commit the keystore or its passwords.
val releaseKeystorePath = signingValue("KALKAN_KEYSTORE_FILE", "kalkan.keystore.file")

android {
    namespace = "io.kalkan.dpi"
    compileSdk = 34

    defaultConfig {
        applicationId = "io.kalkan.dpi"
        minSdk = 26
        targetSdk = 34
        versionCode = 2
        versionName = "0.2.0"
        ndk { abiFilters += listOf("arm64-v8a", "armeabi-v7a") }
    }

    flavorDimensions += "distribution"
    productFlavors {
        create("foss") {
            dimension = "distribution"
            // F-Droid / GitHub: no proprietary SDKs, every feature unlocked.
            buildConfigField("boolean", "IS_FOSS", "true")
        }
        create("play") {
            dimension = "distribution"
            applicationIdSuffix = ".play"
            buildConfigField("boolean", "IS_FOSS", "false")
        }
    }

    signingConfigs {
        if (releaseKeystorePath != null && file(releaseKeystorePath).exists()) {
            create("release") {
                storeFile = file(releaseKeystorePath)
                storePassword = signingValue("KALKAN_KEYSTORE_PASSWORD", "kalkan.keystore.password")
                keyAlias = signingValue("KALKAN_KEY_ALIAS", "kalkan.key.alias")
                keyPassword = signingValue("KALKAN_KEY_PASSWORD", "kalkan.key.password")
            }
        }
    }

    buildTypes {
        release {
            // Without a release keystore the APK stays unsigned (local test builds only).
            signingConfigs.findByName("release")?.let { signingConfig = it }
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
        }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    kotlinOptions { jvmTarget = "17" }
    buildFeatures {
        compose = true
        buildConfig = true
    }
    packaging {
        jniLibs { useLegacyPackaging = false }
        resources { excludes += "/META-INF/{AL2.0,LGPL2.1}" }
    }
    dependenciesInfo {
        // F-Droid rejects the encrypted Google dependency metadata blob.
        includeInApk = false
        includeInBundle = false
    }
}

dependencies {
    implementation(project(":core:native"))

    implementation(libs.androidx.core.ktx)
    implementation(libs.androidx.activity.compose)
    implementation(libs.androidx.lifecycle.runtime.compose)
    implementation(libs.androidx.lifecycle.viewmodel.compose)
    implementation(libs.androidx.lifecycle.service)
    implementation(libs.androidx.navigation.compose)
    implementation(libs.androidx.datastore.preferences)
    implementation(platform(libs.compose.bom))
    implementation(libs.compose.ui)
    implementation(libs.compose.ui.tooling.preview)
    implementation(libs.compose.material3)
    implementation(libs.compose.material.icons.extended)
    implementation(libs.kotlinx.coroutines.android)
    implementation(libs.kotlinx.serialization.json)
    debugImplementation(libs.compose.ui.tooling)

    // Proprietary Google Play Billing lives ONLY in the play flavor.
    "playImplementation"(libs.play.billing.ktx)
    // Billing transitively pulls Fragment 1.1; ActivityResult APIs need >= 1.3.
    "playImplementation"(libs.androidx.fragment.ktx)
}
