import ExpoModulesCore
import MistySessionEngine
import UIKit
import UserNotifications

/// Passes requests to the sign-in engine in `packages/session`, and asks iOS for the few things only an
/// app can: whether Misty may notify, the address notifications go to, and a smaller copy of a picture.
public class SessionModule: Module {
  public func definition() -> ModuleDefinition {
    Name("MistySession")

    AsyncFunction("start") { (ask: String, promise: Promise) in
      SessionModule.setUp
      let context = Unmanaged.passRetained(Waiting(promise)).toOpaque()
      misty_session_start(ask, context) { context, answer in
        guard let context else { return }
        Unmanaged<Waiting>.fromOpaque(context).takeRetainedValue().promise.resolve(answer.map { String(cString: $0) })
      }
    }

    Function("stop") { (id: String) in misty_session_stop(id) }

    AsyncFunction("mayNotify") { (promise: Promise) in
      UNUserNotificationCenter.current().getNotificationSettings { promise.resolve(SessionModule.named($0.authorizationStatus)) }
    }

    /// iOS puts the question once. After that this only gives back the answer.
    AsyncFunction("askToNotify") { (promise: Promise) in
      let center = UNUserNotificationCenter.current()
      center.requestAuthorization(options: [.alert, .sound, .badge]) { _, _ in
        center.getNotificationSettings { promise.resolve(SessionModule.named($0.authorizationStatus)) }
      }
    }

    /// Where Apple delivers this phone's notifications, or nothing if Apple didn't say.
    AsyncFunction("pushAddress") { (promise: Promise) in
      PushSubscriber.address { token in
        promise.resolve(token.map { ["token": $0, "environment": SessionModule.pushEnvironment] })
      }
    }.runOnQueue(.main)

    Function("stopNotifying") { DispatchQueue.main.async { UIApplication.shared.unregisterForRemoteNotifications() } }

    /// Writes the middle square of a picture as a PNG, `side` pixels wide.
    AsyncFunction("squarePicture") { (from: String, to: String, side: Int) in
      guard let picture = UIImage(contentsOfFile: from), picture.size.width > 0, picture.size.height > 0 else { throw UnreadablePicture() }
      let format = UIGraphicsImageRendererFormat()
      format.scale = 1
      let square = CGSize(width: side, height: side)
      let scale = max(square.width / picture.size.width, square.height / picture.size.height)
      let shown = CGSize(width: picture.size.width * scale, height: picture.size.height * scale)
      let png = UIGraphicsImageRenderer(size: square, format: format).pngData { _ in
        picture.draw(in: CGRect(x: (square.width - shown.width) / 2, y: (square.height - shown.height) / 2, width: shown.width, height: shown.height))
      }
      try png.write(to: URL(fileURLWithPath: to), options: .atomic)
    }
  }

  private static let setUp: Void = {
    let defaults = UserDefaults.standard
    let installed = "misty.installed"
    // Before the phone's first unlock nothing kept can be read, which must not look like a new install.
    let readable = DispatchQueue.onMain { UIApplication.shared.isProtectedDataAvailable }
    let about: [String: Any] = [
      "version": Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "",
      "name": UIDevice.current.name,
      "fresh": readable && !defaults.bool(forKey: installed),
    ]
    if let text = try? JSONSerialization.data(withJSONObject: about) { misty_session_set_up(String(decoding: text, as: UTF8.self)) }
    if readable { defaults.set(true, forKey: installed) }
  }()

  private static func named(_ status: UNAuthorizationStatus) -> String {
    switch status {
    case .notDetermined: return "unasked"
    case .denied: return "denied"
    default: return "granted"
    }
  }

  /// Apple has one push service for apps from Xcode and one for all others. The profile the app was
  /// signed with says which. An app from the App Store or TestFlight has none.
  private static let pushEnvironment: String = {
    #if targetEnvironment(simulator)
    return "sandbox"
    #else
    guard let url = Bundle.main.url(forResource: "embedded", withExtension: "mobileprovision"),
      let profile = try? Data(contentsOf: url),
      let key = profile.range(of: Data("<key>aps-environment</key>".utf8))
    else { return "production" }
    let value = String(decoding: profile[key.upperBound...].prefix(64), as: UTF8.self)
    return value.contains("development") ? "sandbox" : "production"
    #endif
  }()
}

/// Keeps a promise alive while the engine works.
private final class Waiting {
  let promise: Promise
  init(_ promise: Promise) { self.promise = promise }
}

private extension DispatchQueue {
  static func onMain<Value>(_ read: () -> Value) -> Value {
    Thread.isMainThread ? read() : main.sync(execute: read)
  }
}

private final class UnreadablePicture: Exception, @unchecked Sendable {
  override var reason: String { "This picture couldn't be read. Choose another one." }
}
