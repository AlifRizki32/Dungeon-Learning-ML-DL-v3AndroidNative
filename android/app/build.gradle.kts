import java.io.File

plugins {
    id("com.android.application")
}

val defaultDebugKeystore = File(
    System.getenv("ANDROID_DEBUG_KEYSTORE")
        ?: "${System.getProperty("user.home")}/.android/debug.keystore"
)
val releaseKeystorePath = System.getenv("RELEASE_KEYSTORE_PATH")?.takeIf { it.isNotBlank() }
val releaseKeystoreFile = releaseKeystorePath?.let { File(it) }?.takeIf { it.isFile }

android {
    namespace = "dungeonlearning.app"
    compileSdk = 36
    buildToolsVersion = "36.0.0"

    defaultConfig {
        applicationId = "dungeonlearning.app"
        minSdk = 29
        targetSdk = 36
        versionCode = 2
        versionName = "3.1.0"

        ndk {
            abiFilters += listOf("arm64-v8a")
        }
    }

    sourceSets {
        getByName("main") {
            // cargo-ndk outputs arm64-v8a/libdungeon_app.so here
            jniLibs.srcDirs("src/main/jniLibs")
        }
    }

    signingConfigs {
        getByName("debug") {
            if (defaultDebugKeystore.isFile) {
                storeFile = defaultDebugKeystore
                storePassword = System.getenv("DEBUG_STORE_PASSWORD") ?: "android"
                keyAlias = System.getenv("DEBUG_KEY_ALIAS") ?: "androiddebugkey"
                keyPassword = System.getenv("DEBUG_KEY_PASSWORD") ?: "android"
            }
        }
        create("release") {
            if (releaseKeystoreFile != null) {
                storeFile = releaseKeystoreFile
                storePassword = System.getenv("RELEASE_STORE_PASSWORD")
                    ?: error("RELEASE_STORE_PASSWORD must be set when RELEASE_KEYSTORE_PATH is provided")
                keyAlias = System.getenv("RELEASE_KEY_ALIAS")
                    ?: error("RELEASE_KEY_ALIAS must be set when RELEASE_KEYSTORE_PATH is provided")
                keyPassword = System.getenv("RELEASE_KEY_PASSWORD")
                    ?: error("RELEASE_KEY_PASSWORD must be set when RELEASE_KEYSTORE_PATH is provided")
            } else if (defaultDebugKeystore.isFile) {
                // Local/dev release signing fallback when production Play keystore env vars are absent
                storeFile = defaultDebugKeystore
                storePassword = System.getenv("DEBUG_STORE_PASSWORD") ?: "android"
                keyAlias = System.getenv("DEBUG_KEY_ALIAS") ?: "androiddebugkey"
                keyPassword = System.getenv("DEBUG_KEY_PASSWORD") ?: "android"
            }
        }
    }

    buildTypes {
        debug {
            isDebuggable = true
            isMinifyEnabled = false
            signingConfig = signingConfigs.getByName("debug")
        }
        release {
            isDebuggable = false
            // Only 2 pure-Java classes (< 20 KB classes.dex); disabling minify preserves all JNI & JS bridges safely
            isMinifyEnabled = false
            isShrinkResources = false
            signingConfig = signingConfigs.getByName("release")
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    packaging {
        jniLibs {
            // Uncompressed page-aligned .so inside APK = faster cold start & less disk usage
            useLegacyPackaging = false
        }
    }

    dependenciesInfo {
        includeInApk = false
        includeInBundle = false
    }

    lint {
        abortOnError = false
    }
}

dependencies {
    // Intentionally empty: 100% pure Android SDK API 36 framework (zero AndroidX/Kotlin bloat)
}
