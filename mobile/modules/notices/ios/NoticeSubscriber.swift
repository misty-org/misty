import ExpoModulesCore
import UIKit
import UserNotifications

/// Hears that a notification was tapped, or that a chat was read on another device. Only used on the main thread.
public class NoticeSubscriber: ExpoAppDelegateSubscriber, UNUserNotificationCenterDelegate {
  /// Set while the app listens. Until then a tap waits here.
  static var opened: ((Notice) -> Void)?
  static var waiting: Notice?

  public func application(_ application: UIApplication, didFinishLaunchingWithOptions launchOptions: [UIApplication.LaunchOptionsKey: Any]? = nil) -> Bool {
    UNUserNotificationCenter.current().delegate = self
    NoticeAnswers.register()
    return true
  }

  public func userNotificationCenter(_ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse, withCompletionHandler done: @escaping () -> Void) {
    if NoticeAnswers.take(response, then: done) { return }
    if response.actionIdentifier == UNNotificationDefaultActionIdentifier, let told = notice(in: response.notification.request.content.userInfo) {
      if let opened = NoticeSubscriber.opened { opened(told) } else { NoticeSubscriber.waiting = told }
    }
    done()
  }

  /// The app shows news itself while it is open, so nothing covers it. How an answer went is shown nowhere else.
  public func userNotificationCenter(_ center: UNUserNotificationCenter, willPresent notification: UNNotification, withCompletionHandler show: @escaping (UNNotificationPresentationOptions) -> Void) {
    show(notification.request.content.userInfo["told"] as? Bool == true ? [.banner, .list] : [])
  }

  public func application(_ application: UIApplication, didReceiveRemoteNotification info: [AnyHashable: Any], fetchCompletionHandler done: @escaping (UIBackgroundFetchResult) -> Void) {
    guard let told = notice(in: info), told["code"] as? String == "read", let space = told["space"] as? String else { return done(.noData) }
    clearNotices(code: "chat", space: space, channel: told["channel"] as? String) { done(.newData) }
  }
}
