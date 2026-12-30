import ExpoModulesCore
import UIKit
import UserNotifications

/// What Misty's server says about a notification, beside what iOS shows of it.
typealias Notice = [String: Any]

func notice(in info: [AnyHashable: Any]) -> Notice? { info["misty"] as? Notice }

/// Takes away the notifications about a chat, or the one about agents or tasks, and sets the number on the icon.
func clearNotices(code: String, space: String?, channel: String?, then done: @escaping () -> Void) {
  let center = UNUserNotificationCenter.current()
  center.getDeliveredNotifications { shown in
    let (read, left) = shown.reduce(into: ([String](), 0)) { found, item in
      guard let told = notice(in: item.request.content.userInfo) else { return }
      let same = space == nil || (told["space"] as? String == space && told["channel"] as? String == channel)
      let matches = told["code"] as? String == code && same
      if matches { found.0.append(item.request.identifier) } else { found.1 += 1 }
    }
    center.removeDeliveredNotifications(withIdentifiers: read)
    DispatchQueue.main.async {
      UIApplication.shared.applicationIconBadgeNumber = left
      done()
    }
  }
}

public class NoticesModule: Module {
  public func definition() -> ModuleDefinition {
    Name("MistyNotices")
    Events("open", "answer")

    OnStartObserving("open") { NoticeSubscriber.opened = { [weak self] told in self?.sendEvent("open", told) } }
    OnStopObserving("open") { NoticeSubscriber.opened = nil }
    OnStartObserving("answer") {
      DispatchQueue.main.async { NoticeAnswers.answered = { [weak self] answer in self?.sendEvent("answer", answer) } }
    }
    OnStopObserving("answer") {
      DispatchQueue.main.async { NoticeAnswers.answered = nil }
    }

    /// The notification Misty was opened with. It is given only once.
    Function("takeOpened") { () -> Notice? in
      defer { NoticeSubscriber.waiting = nil }
      return NoticeSubscriber.waiting
    }

    /// Answers given on a notification before the app listened.
    AsyncFunction("takeAnswers") { () -> [[String: Any]] in NoticeAnswers.takeWaiting() }.runOnQueue(.main)

    /// Says how an answer went. Without a title it went well, and nothing is shown.
    AsyncFunction("answered") { (id: String, title: String?, body: String?, shown: Bool) in
      NoticeAnswers.finish(id, title: title, body: body, shown: shown)
    }.runOnQueue(.main)

    AsyncFunction("clear") { (code: String, space: String?, channel: String?, promise: Promise) in
      clearNotices(code: code, space: space, channel: channel) { promise.resolve() }
    }

    /// Another account opens, so nothing of this one stays on the lock screen or the icon.
    Function("clearAll") {
      UNUserNotificationCenter.current().removeAllDeliveredNotifications()
      DispatchQueue.main.async { UIApplication.shared.applicationIconBadgeNumber = 0 }
    }

    /// What the person lets notifications do, in iOS's own settings.
    AsyncFunction("allowed") { (promise: Promise) in
      UNUserNotificationCenter.current().getNotificationSettings { settings in
        promise.resolve(["count": settings.badgeSetting == .enabled, "sound": settings.soundSetting == .enabled])
      }
    }

    AsyncFunction("openSettings") {
      let address = if #available(iOS 16.0, *) { UIApplication.openNotificationSettingsURLString } else { UIApplication.openSettingsURLString }
      if let url = URL(string: address) { UIApplication.shared.open(url) }
    }.runOnQueue(.main)
  }
}
