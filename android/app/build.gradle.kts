plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("org.jetbrains.kotlin.plugin.compose")
}

android {
    namespace = "com.thenoobtheorist.hermit"
    compileSdk = 35

    defaultConfig {
        applicationId = "com.thenoobtheorist.hermit"
        minSdk = 26
        targetSdk = 35
        versionCode = 1
        versionName = "0.1.0"

        ndk {
            abiFilters += listOf("arm64-v8a", "x86_64")
        }
    }

    signingConfigs {
        create("release") {
            val storePath = project.findProperty("android.injected.signing.store.file") as String?
            if (storePath != null) {
                storeFile = file(storePath)
                storePassword = project.findProperty("android.injected.signing.store.password") as String?
                keyAlias = project.findProperty("android.injected.signing.key.alias") as String?
                keyPassword = project.findProperty("android.injected.signing.key.password") as String?
            }
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = false
            val storePath = project.findProperty("android.injected.signing.store.file") as String?
            if (storePath != null) {
                signingConfig = signingConfigs.getByName("release")
            }
            proguardFiles(
                getDefaultProguardFile("proguard-android-optimize.txt"),
                "proguard-rules.pro"
            )
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    kotlinOptions {
        jvmTarget = "17"
    }

    buildFeatures {
        compose = true
    }
}

dependencies {
    val composeBom = platform("androidx.compose:compose-bom:2024.10.01")
    implementation(composeBom)
    implementation("androidx.core:core-ktx:1.15.0")
    implementation("androidx.activity:activity-compose:1.9.3")
    implementation("androidx.lifecycle:lifecycle-viewmodel-compose:2.8.7")
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.ui:ui-graphics")
    implementation("androidx.compose.ui:ui-tooling-preview")
    implementation("androidx.compose.material3:material3")
    implementation("androidx.compose.material:material-icons-extended")

    // UniFFI 0.28 Kotlin bindings runtime dependency
    implementation("net.java.dev.jna:jna:5.15.0@aar")

    // Native P2P Mesh WebRTC SDK (Zero WebView, no LiveKit)
    implementation("io.getstream:stream-webrtc-android:1.3.1")
}
