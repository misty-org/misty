import ExpoModulesCore
import UIKit

/// Hears from Apple where this phone's notifications go. Only used on the main thread.
public class PushSubscriber: ExpoAppDelegateSubscriber {
  private static var waiting: [(String?) -> Void] = []

  static func address(_ told: @escaping (String?) -> Void) {
    waiting.append(told)
    if waiting.count == 1 { UIApplication.shared.registerForRemoteNotifications() }
  }

  private static func tell(_ token: String?) {
    let told = waiting
    waiting = []
    told.forEach { $0(token) }
  }

  public func application(_ application: UIApplication, didRegisterForRemoteNotificationsWithDeviceToken deviceToken: Data) {
    PushSubscriber.tell(deviceToken.map { String(format: "%02x", $0) }.joined())
  }

  public func application(_ application: UIApplication, didFailToRegisterForRemoteNotificationsWithError error: Error) {
    PushSubscriber.tell(nil)
  }
}
