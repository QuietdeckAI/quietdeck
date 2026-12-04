// Quietdeck's phone app for iOS and Android: one Kotlin Multiplatform project (sc-9230), modelled on Fleetlayer's
// (apps/mobile there). `shared` holds the deck's client and every screen (Compose Multiplatform); `androidApp` and
// `iosApp` (an Xcode project, iosApp/project.yml) are thin hosts.
pluginManagement {
    repositories {
        google()
        // Google's mirror of Maven Central first: Maven Central answers GitHub's busy runners with HTTP 429.
        maven("https://maven-central.storage-download.googleapis.com/maven2/")
        mavenCentral()
        gradlePluginPortal()
    }
}
dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories {
        google()
        // Google's mirror of Maven Central first: Maven Central answers GitHub's busy runners with HTTP 429.
        maven("https://maven-central.storage-download.googleapis.com/maven2/")
        mavenCentral()
    }
}
rootProject.name = "quietdeck-mobile"
include(":shared", ":androidApp")
