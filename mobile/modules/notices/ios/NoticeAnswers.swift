import ExpoModulesCore
import UIKit
import UserNotifications

/// What the person did on a notification itself, for the app to carry out. Only used on the main thread.
enum NoticeAnswers {
  /// Set while the app listens. Until then an answer waits here.
  static var answered: (([String: Any]) -> Void)?
  private static var waiting: [[String: Any]] = []
  private static var pending: [String: Pending] = [:]

  private struct Pending {
    let told: Notice
    let done: () -> Void
    let task: UIBackgroundTaskIdentifier
  }

  private static let actions = ["allow", "deny", "reply", "show"]
  /// iOS gives an answer about thirty seconds in all.
  private static let patience: TimeInterval = 25

  /// The server names one of these when a notification is about one request, or one chat that finished. Each needs an
  /// unlocked phone. The ones that end in "shown" already say what the agent asks, and only there can a request be
  /// allowed or a question answered: nobody says yes to something they haven't seen.
  static func register() {
    let allow = UNNotificationAction(identifier: "allow", title: "Allow", options: [.authenticationRequired])
    let deny = UNNotificationAction(identifier: "deny", title: "Don’t allow", options: [.authenticationRequired])
    let show = UNNotificationAction(identifier: "show", title: "Show what it says", options: [.authenticationRequired])
    let answer = UNTextInputNotificationAction(identifier: "reply", title: "Answer", options: [.authenticationRequired], textInputButtonTitle: "Send", textInputPlaceholder: "Your answer")
    let reply = UNTextInputNotificationAction(identifier: "reply", title: "Reply", options: [.authenticationRequired], textInputButtonTitle: "Send", textInputPlaceholder: "What next?")
    let kinds: [(String, first: [UNNotificationAction], shown: [UNNotificationAction])] = [
      ("approval", [show, deny], [allow, deny]),
      ("question", [show], [answer]),
      ("reply", [reply, show], [reply]),
    ]
    let categories = kinds.flatMap { name, first, shown in
      [
        UNNotificationCategory(identifier: "misty.\(name)", actions: first, intentIdentifiers: []),
        UNNotificationCategory(identifier: "misty.\(name).shown", actions: shown, intentIdentifiers: []),
      ]
    }
    UNUserNotificationCenter.current().setNotificationCategories(Set(categories))
  }

  /// Hands an answer to the app, and keeps the app awake until it says how that went. False when it isn't an answer.
  static func take(_ response: UNNotificationResponse, then done: @escaping () -> Void) -> Bool {
    let action = response.actionIdentifier
    guard actions.contains(action), let told = notice(in: response.notification.request.content.userInfo) else { return false }
    let id = UUID().uuidString
    let late = action == "show" ? "Misty couldn’t load it" : "Your answer may not have been sent"
    let task = UIApplication.shared.beginBackgroundTask(withName: "Answer an agent") {
      finish(id, title: late, body: "Open the chat to see.")
    }
    pending[id] = Pending(told: told, done: done, task: task)
    var answer: [String: Any] = ["id": id, "action": action, "notice": told]
    if let text = (response as? UNTextInputNotificationResponse)?.userText { answer["text"] = text }
    if let answered { answered(answer) } else {
      waiting.append(answer)
      startApp()
    }
    DispatchQueue.main.asyncAfter(deadline: .now() + patience) {
      finish(id, title: late, body: "Open the chat to see.")
    }
    return true
  }

  /// Everything that came before the app listened. Each is given only once.
  static func takeWaiting() -> [[String: Any]] {
    defer { waiting = [] }
    return waiting
  }

  /// Ends an answer. With a title, the person is told on the lock screen how it went.
  static func finish(_ id: String, title: String?, body: String?, shown: Bool = false) {
    guard let ended = pending.removeValue(forKey: id) else { return }
    waiting.removeAll { $0["id"] as? String == id }
    let end = {
      ended.done()
      UIApplication.shared.endBackgroundTask(ended.task)
    }
    guard let title else { return end() }
    let content = UNMutableNotificationContent()
    content.title = title
    content.body = body ?? ""
    content.threadIdentifier = "agents"
    content.userInfo = ["misty": ended.told, "told": true]
    if shown, let ask = ended.told["ask"] as? String { content.categoryIdentifier = "misty.\(ask).shown" }
    if !shown { content.sound = .default }
    UNUserNotificationCenter.current().add(UNNotificationRequest(identifier: id, content: content, trigger: nil)) { _ in
      DispatchQueue.main.async(execute: end)
    }
  }

  /// iOS can start Misty for an answer without opening it. Then there is no window, and nothing else would run the app.
  private static func startApp() {
    guard UIApplication.shared.connectedScenes.isEmpty, let app = UIApplication.shared.delegate else { return }
    let held = Mirror(reflecting: app).children.first { $0.label == "reactNativeFactory" }?.value
    guard let factory = held as? ExpoReactNativeFactoryProtocol else { return }
    // The view isn't shown. Making it starts the app, and the window goes on with the same one if Misty is opened.
    _ = factory.recreateRootView(withBundleURL: nil, moduleName: nil, initialProps: nil, launchOptions: nil)
  }
}
