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
- **Signing in** (`app/AppModel.kt`): the person types the deck's address; the app opens the deck's
  `/phone?state=…` page in the system's sign-in sheet (`ASWebAuthenticationSession` with Safari's cookies, a Custom
  Tab on Android, whose `ai.quietdeck.app` intent filter brings the answer back to `MainActivity`). There they sign in
  as in a browser and tap "Sign in the app"; the page hands back a one-time code, which the app checks against its
  `state` and swaps for the phone's token (`qdp_…`, docs/api.md "Sign-in"). The token lives in the Keychain (service
  `ai.quietdeck.app`, this device only) or in a file sealed by an Android Keystore key; the deck's address in
  UserDefaults or SharedPreferences. Settings on the deck lists the phone and signs it out.
- **The deck's API** (`core/DeckClient.kt`): Ktor's client over URLSession or OkHttp, the v1 routes with the phone's
  token, and the event stream (`/events`, server-sent events), opened again after it drops, refetching what changed.
- **The Inbox** draws the triage report (`core/ReportText.kt` reads its Markdown and its `<Default>` and `<Ask>`
  tags), read-only until stage 3.
- **The made-up deck:** "Look around a demo deck" on the sign-in screen, or `-demo` at launch, opens on
  `demo/DemoDeck.kt`, answered inside the app through Ktor's mock engine; it keeps nothing on the phone.
- **The icon** is the deck's (`web/public/icon.svg`), drawn as PNGs by `scripts/make-icons.py`.
- Launch arguments: `-demo` (the made-up deck), `-demoTheme light` or `dark` (otherwise it follows the phone). On iOS
  pass them to `xcrun simctl launch`; on Android as the activity's `args` extra
  (`adb shell am start -n ai.quietdeck.app/ai.quietdeck.mobile.android.MainActivity --es args "-demo -demoTheme light"`).
- While docspring-dev is down, `QUIETDECK_DEV_HOST=… QUIETDECK_DEV_SLOT=… scripts/on-dev kmp …` builds on an overflow
  box (`scripts/on-dev`'s header).

## Stages (sc-9230)

1. The skeleton: builds on the build server, in CI and on a Mac.
2. The deck's API client, signing in from the phone, and the Inbox read-only.
3. Approving (cards, defaults, Approve All), Work, Status and Sessions.
4. Push notifications, polish, and a build on Nathan's phone.
