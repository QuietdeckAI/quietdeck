// Android's host for the shared app: an activity that shows it.
plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.compose.compiler)
}

android {
    namespace = "ai.quietdeck.mobile.android"
    // Compose 1.13 needs API 37.1 or later: 37.2.
    compileSdk { version = release(libs.versions.android.compileSdk.get().toInt()) { minorApiLevel = 2 } }
    defaultConfig {
        applicationId = "ai.quietdeck.app"
        minSdk = libs.versions.android.minSdk.get().toInt()
        targetSdk = libs.versions.android.compileSdk.get().toInt()
        versionCode = 1
        versionName = "0.1.0"
    }
    buildFeatures { compose = true }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

dependencies {
    implementation(project(":shared"))
    implementation(libs.activity.compose)
    implementation(libs.fragment)
}
