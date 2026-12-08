// Adapted from Fleetlayer's apps/mobile/iosApp/NotificationService/NotificationService.swift (Apache-2.0, same
// owner): one deck's key in place of one per fleet.
import Foundation
import Security
import UserNotifications

/// Opens each ping before it's shown (sc-9545). The relay and Apple carry only `s`, the ping sealed to this phone's key
/// (in the App Group's Keychain, kept by the app's IosPush); this opens it and shows what it says. Anything that doesn't
/// open is shown as the relay's own words for the app.
final class NotificationService: UNNotificationServiceExtension {
    private var deliver: ((UNNotificationContent) -> Void)?
    private var fallback: UNMutableNotificationContent?

    override func didReceive(_ request: UNNotificationRequest, withContentHandler handler: @escaping (UNNotificationContent) -> Void) {
        deliver = handler
        let content = (request.content.mutableCopy() as? UNMutableNotificationContent) ?? UNMutableNotificationContent()
        fallback = content
        if #available(iOS 26.0, *), let opened = Self.open(request.content.userInfo) {
            content.title = opened.title
            content.body = opened.body
            var info = content.userInfo
            info.removeValue(forKey: "s")
            if let open = opened.open { info["open"] = open }
            content.userInfo = info
        }
        handler(content)
        deliver = nil
    }

    override func serviceExtensionTimeWillExpire() {
        if let deliver, let fallback { deliver(fallback) }
        deliver = nil
    }

    private struct Opened {
        let title: String
        let body: String
        /// What a tap opens, as JSON (`{"ping": 7}`).
        let open: String?
    }

    @available(iOS 26.0, *)
    private static func open(_ info: [AnyHashable: Any]) -> Opened? {
        guard let sealed = info["s"] as? String, let file = Data(base64Encoded: sealed), let seed = seed(),
            let identity = try? AgePqIdentity(seed: seed), let plain = identity.open(file),
            let note = try? JSONSerialization.jsonObject(with: plain) as? [String: Any],
            note["v"] as? Int == 1, let title = note["title"] as? String
        else { return nil }
        var open: String?
        if let o = note["open"], !(o is NSNull), let data = try? JSONSerialization.data(withJSONObject: o) {
            open = String(data: data, encoding: .utf8)
        }
        return Opened(title: title, body: note["body"] as? String ?? "", open: open)
    }

    /// The phone's key for its deck: the seed in the registration the app keeps (IosPush, Push.ios.kt).
    private static func seed() -> Data? {
        var query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: "ai.quietdeck.mobile.push",
            kSecAttrAccount as String: "deck",
            kSecReturnData as String: true,
        ]
        if let group = Bundle.main.object(forInfoDictionaryKey: "QuietdeckAppGroup") as? String, !group.isEmpty {
            query[kSecAttrAccessGroup as String] = group
        }
        var out: CFTypeRef?
        guard SecItemCopyMatching(query as CFDictionary, &out) == errSecSuccess, let data = out as? Data,
            let kept = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
            let seed = (kept["seed"] as? String).flatMap({ Data(base64Encoded: $0) }), seed.count == 32
        else { return nil }
        return seed
    }
}
