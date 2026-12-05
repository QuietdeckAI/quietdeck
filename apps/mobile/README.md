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
- **Signing in** (`app/AppModel.kt`): the person types the deck's address, and the app checks it's a deck
  (`/.well-known/quietdeck`) before anything opens. Then it opens the deck's `/phone?state=…&code_challenge=…` page in
  the system's sign-in sheet (`ASWebAuthenticationSession` with Safari's cookies, a Custom Tab on Android, whose
  `ai.quietdeck.app` intent filter brings the answer back to `MainActivity`). There they sign in as in a browser if
  they aren't already, and the page goes straight back with a one-time code. The app checks the code against its
  `state` and swaps it, with its PKCE verifier, for the phone's token (`qdp_…`, docs/api.md "Sign-in"). On iOS, a deck
  on the local network fails with -1009 until the person answers the Local Network prompt
  (`NSLocalNetworkUsageDescription`), so the app retries quietly for up to two minutes (`patiently`). The token lives in the Keychain (service
  `ai.quietdeck.app`, this device only) or in a file sealed by an Android Keystore key; the deck's address in
  UserDefaults or SharedPreferences. Settings on the deck lists the phone and signs it out.
- **The deck's API** (`core/DeckClient.kt`): Ktor's client over URLSession or OkHttp, the v1 routes with the phone's
  token, and the event stream (`/events`, server-sent events), opened again after it drops, refetching what changed.
- **The reports** (`ui/ReportScreen.kt`): each of the deck's documents (`/documents`: the Inbox, Work…) is a tab
  at the bottom, drawn from its report's Markdown (`core/ReportText.kt` reads it and its `<Default>` and `<Ask>`
  tags). Change on a default, a choice or Other on a question, and a reply in a question panel wait five seconds with
  Undo (`AppModel.answer` and `takeBack`), then go to `/report/answers`. Approve All sends the cards of the defaults
  visible in the list at the tap as `on_screen` (they settle in a second rather than five), sends any answer still in
  its window first, then shows Undo with the seconds left, and Stop while anything runs. Toasts say what Approve All
  left alone or what didn't send; buttons tap with haptics.
- **A default's own Approve** sends its open cards alone (`/decisions/approve-all` with `single` and all of them
  `on_screen`), with Undo in the toast while the deck holds them.
- **Focus** (`ui/FocusScreen.kt`, `core/Focus.kt`): every item the reports wait on, in Needs you, In progress and
  Done (the web app's `reportItems` and `statusOf`); an item opens on its own with its defaults and questions,
  Approve for its cards, and Next or a swipe to the next item that needs you.
- **Status and Sessions** (`ui/BoardScreens.kt`): the agents' board (`/board`) grouped as on the web, with progress,
  stories and PRs, and every session (`/sessions`), running ones first. Pull down to refresh; the event stream
  refreshes what changed.
- **On the phone** (`app/Keeping.kt`, `app/Files.kt`): what the deck last showed (the documents, each report, the
  board, the sessions) is kept in the app's folder, so a tab opens with it at once, and with no connection, while a
  fresh copy comes. An answer, Approve All or a card's own Approve that can't reach the deck (no connection, the deck
  restarting: no answer or 502–504) goes into the outbox (`outbox.json`). It's sent in order when the deck answers:
  when the event stream is back, or after 5 seconds doubling to a minute. A queued answer shows "Will send" on its
  item, with Undo, and the header shows how many are waiting. The deck still checks each one against the report's and
  cards' versions, so one that's out of date by then is refused with a toast. Signing out forgets all of it.
- **The frame** (`ui/Shell.kt`, `ui/Symbols.kt`, after Fleetlayer's app): a floating glass tab bar, with a symbol over
  each label, that blurs what scrolls under it. Approve All, and Next and Approve in Focus, float above it in the
  corner. The pull-to-refresh indicator shows only for the person's own pull (`Refreshable`). Loads in the background
  show a small spinner beside the ••• menu instead, for at least half a second, then fade out (`AppModel.busy`).
  Tapping the top of the screen, or the tab you're on, scrolls to the top (`ScrollsToTop`).
- **Settings** (`ui/SettingsScreen.kt`), from the ••• menu, slides in over the tabs (`ui/Navigation.kt`, Fleetlayer's
  navigation stack: Back, the iOS edge swipe or Android's back). The theme is kept on the phone. The undo window is
  the deck's own setting: the phone sends back every setting as it came, changing only that one. The phones signed in
  to the deck are listed, and any of them can be signed out from there.
- **The made-up deck:** "Look around a demo deck" on the sign-in screen, or `-demo` at launch, opens on
  `demo/DemoDeck.kt`, answered inside the app through Ktor's mock engine: an Inbox and Work, a board and sessions, and
  Approve All, Undo and answers that change it while the app runs; it keeps nothing on the phone.
- **The icon** is the deck's (`web/public/icon.svg`), drawn as PNGs by `scripts/make-icons.py`. On iOS 26,
  `iosApp/AppIcon.icon` (Icon Composer) keeps it matte, without the glass sheen; copy the 1024 PNG into it when the
  icon changes.
- Launch arguments: `-demo` (the made-up deck), `-demoTheme light` or `dark` (otherwise Settings' choice, or the
  phone's), `-tab Status` (opens on that tab) and `-open settings` (opens on Settings). On iOS
  pass them to `xcrun simctl launch`; on Android as the activity's `args` extra
  (`adb shell am start -n ai.quietdeck.app/ai.quietdeck.mobile.android.MainActivity --es args "-demo -demoTheme light"`).
- While docspring-dev is down, `QUIETDECK_DEV_HOST=… QUIETDECK_DEV_SLOT=… scripts/on-dev kmp …` builds on an overflow
  box (`scripts/on-dev`'s header).

## Stages (sc-9230)

1. The skeleton: builds on the build server, in CI and on a Mac.
2. The deck's API client, signing in from the phone, and the Inbox read-only.
3. Approving (cards, defaults, Approve All), Work, Status and Sessions.
4. Push notifications, polish, and a build on Nathan's phone.
