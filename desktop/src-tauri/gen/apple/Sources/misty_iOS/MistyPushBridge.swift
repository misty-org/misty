import Foundation
import UIKit
import UserNotifications

@_silgen_name("misty_ios_apns_token")
private func misty_ios_apns_token(_ hex: UnsafePointer<CChar>)

/// Bridges iOS APNs registration into Rust FFI.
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
        completionHandler([.banner, .sound])
    }

    public func userNotificationCenter(
        _ center: UNUserNotificationCenter,
        didReceive response: UNNotificationResponse,
        withCompletionHandler completionHandler: @escaping () -> Void
    ) {
        if let prev = previousNotificationDelegate,
           prev.responds(to: #selector(UNUserNotificationCenterDelegate.userNotificationCenter(_:didReceive:withCompletionHandler:))) {
            prev.userNotificationCenter?(center, didReceive: response, withCompletionHandler: completionHandler)
            return
        }
        completionHandler()
    }
}
