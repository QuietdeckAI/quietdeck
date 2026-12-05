import Shared
import SwiftUI
import UserNotifications

/// iOS's host for the shared app: the screens are all Compose Multiplatform, from ../shared.
@main
struct QuietdeckApp: App {
    @UIApplicationDelegateAdaptor(AppDelegate.self) private var delegate

    var body: some Scene {
        WindowGroup {
            SharedApp().ignoresSafeArea()
        }
    }
}

private struct SharedApp: UIViewControllerRepresentable {
    func makeUIViewController(context: Context) -> UIViewController {
        MainViewControllerKt.MainViewController()
    }

    func updateUIViewController(_ controller: UIViewController, context: Context) {}
}

/// Pings (sc-9545): what only Swift can do for the shared app's IosPush, Apple's token and the X-Wing key's recipient
/// (CryptoKit, iOS 26). Adapted from Fleetlayer's FleetlayerApp.swift (Apache-2.0, same owner).
final class AppDelegate: NSObject, UIApplicationDelegate, UNUserNotificationCenterDelegate {
    func application(_ application: UIApplication, didFinishLaunchingWithOptions options: [UIApplication.LaunchOptionsKey: Any]? = nil) -> Bool {
        let bridge = IosPushBridge.shared
        if #available(iOS 26.0, *) {
            bridge.recipient = { seed in (try? AgePqIdentity(seed: seed as Data))?.recipient }
            bridge.askApple = { UIApplication.shared.registerForRemoteNotifications() }
        }
        UNUserNotificationCenter.current().delegate = self
        return true
    }

    func application(_ application: UIApplication, didRegisterForRemoteNotificationsWithDeviceToken token: Data) {
        IosPushBridge.shared.tokenArrived(token: token)
    }

    func application(_ application: UIApplication, didFailToRegisterForRemoteNotificationsWithError error: Error) {
        IosPushBridge.shared.tokenFailed()
    }

    /// Shown while the app is open too: a ping is worth seeing whatever screen is up.
    nonisolated func userNotificationCenter(
        _ center: UNUserNotificationCenter, willPresent notification: UNNotification,
        withCompletionHandler done: @escaping (UNNotificationPresentationOptions) -> Void
    ) {
        done([.banner, .list, .sound])
    }
}
