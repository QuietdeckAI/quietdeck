# The phone app

Quietdeck's phone app (sc-9230): one Kotlin Multiplatform project with shared Compose Multiplatform screens, for iOS
and Android alike, modelled on Fleetlayer's (`apps/mobile` in the fleetlayer repo; NOTICE says what came from it). It
talks to the deck over its published v1 API (`api/openapi.json`), so the deck saved to the Home Screen is no longer the
only way onto a phone.

| Folder | What it is |
| --- | --- |
| `shared/` | The Kotlin Multiplatform module: the deck's client and every screen, for Android, iOS and the JVM. |
| `androidApp/` | Android's host: an activity that shows the shared app. Application ID `ai.quietdeck.app`. |
| `iosApp/` | iOS's host: an Xcode project (`xcodegen generate` there) whose build compiles `shared` into `Shared.framework`. Bundle ID `ai.quietdeck.app`. |

## Building

- **Shared tests and the Android APK** run on the build server: `scripts/on-dev kmp test` (the default) and
  `scripts/on-dev kmp android` (the APK comes back to `apps/mobile/out/quietdeck-debug.apk`). Versions:
  `kmp-versions.env` for the toolchain, `gradle/libs.versions.toml` for the libraries.
- **iOS** builds on a Mac with Xcode and a JDK 17 or later: `cd iosApp && xcodegen generate`, then build the
  `Quietdeck` scheme. Its build phase runs Gradle for the framework; set `JAVA_HOME` if `/usr/libexec/java_home`
  doesn't find the JDK. `./gradlew :shared:iosSimulatorArm64Test` runs the shared tests on the simulator. A build for
  a phone signs with the DocSpring team, given on the command line (`DEVELOPMENT_TEAM=…`), never kept in the repository.
- CI: `.github/workflows/mobile.yml`.
- **The icon** is the deck's (`web/public/icon.svg`), drawn as PNGs by `scripts/make-icons.py`.
- `-demoTheme light` or `dark` as a launch argument picks the theme (otherwise it follows the phone). On iOS pass it
  to `xcrun simctl launch`; on Android as the activity's `args` extra
  (`adb shell am start -n ai.quietdeck.app/ai.quietdeck.mobile.android.MainActivity --es args "-demoTheme light"`).

## Stages (sc-9230)

1. The skeleton: builds on the build server, in CI and on a Mac.
2. The deck's API client, signing in from the phone, and the Inbox read-only.
3. Approving (cards, defaults, Approve All), Work, Status and Sessions.
4. Push notifications, polish, and a build on Nathan's phone.
