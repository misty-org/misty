import Foundation
import UIKit
import UserNotifications

@_silgen_name("misty_ios_apns_token")
private func misty_ios_apns_token(_ hex: UnsafePointer<CChar>)

@_silgen_name("misty_ios_push_opened")
private func misty_ios_push_opened(_ route: UnsafePointer<CChar>)

/// Bridges iOS APNs registration and notification tap callbacks into Rust FFI.
@objc(MistyPushBridge)
public final class MistyPushBridge: NSObject, UNUserNotificationCenterDelegate {
    @objc public static let shared = MistyPushBridge()

    private weak var previousNotificationDelegate: UNUserNotificationCenterDelegate?

    private override init() {
        super.init()
    }

    @objc public static func install() {
        shared.installNotificationCenterDelegate()
        // Re-register on launch to refresh rotated tokens without prompting
        // for permission or replaying a previously denied request.
        UNUserNotificationCenter.current().getNotificationSettings { settings in
            guard [.authorized, .provisional, .ephemeral].contains(settings.authorizationStatus) else { return }
            DispatchQueue.main.async { UIApplication.shared.registerForRemoteNotifications() }
        }
    }

    private func installNotificationCenterDelegate() {
        let center = UNUserNotificationCenter.current()
        if center.delegate !== self {
            previousNotificationDelegate = center.delegate
            center.delegate = self
        }
    }

    @objc(forwardDeviceToken:)
    public static func forwardDeviceToken(_ deviceToken: Data) {
        let hex = deviceToken.map { String(format: "%02x", $0) }.joined()
        hex.withCString { ptr in
            misty_ios_apns_token(ptr)
        }
    }

    @objc(forwardOpenedRoute:)
    public static func forwardOpenedRoute(_ route: String) {
        let trimmed = route.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return }
        trimmed.withCString { ptr in
            misty_ios_push_opened(ptr)
        }
    }

    // MARK: - UNUserNotificationCenterDelegate

    public func userNotificationCenter(
        _ center: UNUserNotificationCenter,
        willPresent notification: UNNotification,
        withCompletionHandler completionHandler: @escaping (UNNotificationPresentationOptions) -> Void
    ) {
        if let prev = previousNotificationDelegate,
           prev.responds(to: #selector(UNUserNotificationCenterDelegate.userNotificationCenter(_:willPresent:withCompletionHandler:))) {
            prev.userNotificationCenter?(center, willPresent: notification, withCompletionHandler: completionHandler)
            return
        }
        completionHandler([.banner, .sound, .badge])
    }

    public func userNotificationCenter(
        _ center: UNUserNotificationCenter,
        didReceive response: UNNotificationResponse,
        withCompletionHandler completionHandler: @escaping () -> Void
    ) {
        let userInfo = response.notification.request.content.userInfo
        if response.actionIdentifier == UNNotificationDefaultActionIdentifier,
           let route = extractRoute(from: userInfo) {
            MistyPushBridge.forwardOpenedRoute(route)
        }

        if let prev = previousNotificationDelegate,
           prev.responds(to: #selector(UNUserNotificationCenterDelegate.userNotificationCenter(_:didReceive:withCompletionHandler:))) {
            prev.userNotificationCenter?(center, didReceive: response, withCompletionHandler: completionHandler)
            return
        }
        completionHandler()
    }

    private func extractRoute(from userInfo: [AnyHashable: Any]) -> String? {
        for key in ["route", "url", "thread_route", "deep_link"] {
            if let value = userInfo[key] as? String, !value.isEmpty {
                return value
            }
        }
        if let misty = userInfo["misty"] as? [AnyHashable: Any] {
            for key in ["route", "url", "thread_route"] {
                if let value = misty[key] as? String, !value.isEmpty {
                    return value
                }
            }
        }
        return nil
    }
}
