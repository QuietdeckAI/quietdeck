// The deck's client and every screen, for Android, iOS and the JVM (where the tests run fastest).
plugins {
    alias(libs.plugins.kotlin.multiplatform)
    alias(libs.plugins.kotlin.serialization)
    alias(libs.plugins.android.kmp.library)
    alias(libs.plugins.compose.multiplatform)
    alias(libs.plugins.compose.compiler)
}

kotlin {
    android {
        namespace = "ai.quietdeck.mobile.shared"
        compileSdk { version = release(libs.versions.android.compileSdk.get().toInt()) { minorApiLevel = 2 } }
        minSdk = libs.versions.android.minSdk.get().toInt()
        withHostTest {}
        // Compose resources (fonts) are packaged as Android resources.
        androidResources { enable = true }
    }
    jvm()
    listOf(iosArm64(), iosSimulatorArm64()).forEach { target ->
        target.binaries.framework {
            baseName = "Shared"
            isStatic = true
        }
    }
    jvmToolchain(17)

    sourceSets {
        commonMain.dependencies {
            implementation(libs.compose.runtime)
            implementation(libs.compose.foundation)
            implementation(libs.compose.material3)
            implementation(libs.compose.ui)
            implementation(libs.compose.components.resources)
            implementation(libs.navigationevent.compose)
            implementation(libs.kotlinx.coroutines.core)
            implementation(libs.kotlinx.serialization.json)
            implementation(libs.ktor.client.core)
            // The made-up deck answers inside the app through Ktor's mock engine (demo/DemoDeck.kt).
            implementation(libs.ktor.client.mock)
        }
        androidMain.dependencies {
            implementation(libs.activity.compose)
            // The sign-in sheet (Custom Tabs), over the host's FragmentActivity.
            implementation(libs.browser)
            implementation(libs.fragment)
            implementation(libs.ktor.client.okhttp)
            // push/AgePq.kt opens push notifications.
            implementation(libs.bouncycastle)
        }
        jvmMain.dependencies {
            implementation(libs.ktor.client.okhttp)
            implementation(libs.bouncycastle)
        }
        iosMain.dependencies {
            implementation(libs.ktor.client.darwin)
        }
        // Files.java.kt (one java.io version of the phone's folder) and push/AgePq.kt, for both.
        androidMain { kotlin.srcDir("src/javaShared/kotlin") }
        jvmMain { kotlin.srcDir("src/javaShared/kotlin") }
        jvmTest.dependencies {
            // Skia for this machine, to draw the screens to pictures (ScreensTest).
            implementation(compose.desktop.currentOs)
        }
        commonTest.dependencies {
            implementation(kotlin("test"))
            implementation(libs.kotlinx.coroutines.test)
        }
    }
}

compose.resources {
    packageOfResClass = "ai.quietdeck.mobile.resources"
    publicResClass = false
}
