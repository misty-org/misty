import ExpoModulesCore
import UIKit
import UserNotifications

/// What Misty's server says about a notification, beside what iOS shows of it.
typealias Notice = [String: Any]

func notice(in info: [AnyHashable: Any]) -> Notice? { info["misty"] as? Notice }

/// Takes away the notifications about a chat, or with no Space the one about agents, and sets the number on the icon.
func clearNotices(space: String?, channel: String?, then done: @escaping () -> Void) {
  let center = UNUserNotificationCenter.current()
  center.getDeliveredNotifications { shown in
    let (read, left) = shown.reduce(into: ([String](), 0)) { found, item in
      guard let told = notice(in: item.request.content.userInfo) else { return }
      let matches = space == nil
        ? told["code"] as? String == "agents"
        : told["space"] as? String == space && told["channel"] as? String == channel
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
    Events("open")

    OnStartObserving { NoticeSubscriber.opened = { [weak self] told in self?.sendEvent("open", told) } }
    OnStopObserving { NoticeSubscriber.opened = nil }

    /// The notification Misty was opened with. It is given only once.
    Function("takeOpened") { () -> Notice? in
      defer { NoticeSubscriber.waiting = nil }
      return NoticeSubscriber.waiting
    }

    AsyncFunction("clear") { (space: String?, channel: String?, promise: Promise) in
      clearNotices(space: space, channel: channel) { promise.resolve() }
    }
  }
}
