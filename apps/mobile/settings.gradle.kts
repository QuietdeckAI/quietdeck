// Quietdeck's phone app for iOS and Android: one Kotlin Multiplatform project (sc-9230), modelled on Fleetlayer's
// (apps/mobile there). `shared` holds the deck's client and every screen (Compose Multiplatform); `androidApp` and
// `iosApp` (an Xcode project, iosApp/project.yml) are thin hosts.
pluginManagement {
    repositories {
        google()
        mavenCentral()
        gradlePluginPortal()
    }
}
dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories {
        google()
        mavenCentral()
    }
}
rootProject.name = "quietdeck-mobile"
include(":shared", ":androidApp")
