// Minimal wrapper around the Rust library: NativeActivity plus a small Java
// helper for self-updates (app.tidemark.Updater / UpdateProvider).
// The native library (src/main/jniLibs) and the world pack (src/main/assets)
// are produced by scripts/build-apk before Gradle runs.

plugins {
    id("com.android.application")
}

val versionCodeEnv = (System.getenv("TIDEMARK_VERSION_CODE") ?: "1").toInt()
val keystorePath: String? = System.getenv("TIDEMARK_KEYSTORE")

android {
    namespace = "app.tidemark"
    compileSdk = 34
    ndkVersion = "27.2.12479018"

    defaultConfig {
        applicationId = "app.tidemark"
        minSdk = 26
        targetSdk = 34
        versionCode = versionCodeEnv
        versionName = "0.2.$versionCodeEnv"
        ndk {
            abiFilters += listOf("arm64-v8a")
        }
    }

    signingConfigs {
        create("stable") {
            if (keystorePath != null) {
                storeFile = file(keystorePath)
                storePassword = System.getenv("TIDEMARK_KEYSTORE_PASSWORD")
                keyAlias = System.getenv("TIDEMARK_KEY_ALIAS")
                keyPassword = System.getenv("TIDEMARK_KEY_PASSWORD")
            }
        }
    }

    buildTypes {
        getByName("release") {
            isMinifyEnabled = false
            // A stable key keeps updates installable over older versions.
            signingConfig = if (keystorePath != null) signingConfigs.getByName("stable") else signingConfigs.getByName("debug")
        }
    }

    packaging {
        jniLibs {
            // keep libraries compressed in the APK (smaller download)
            useLegacyPackaging = true
        }
    }

    androidResources {
        noCompress += listOf()
    }
}
