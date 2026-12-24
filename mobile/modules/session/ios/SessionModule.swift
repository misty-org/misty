import CryptoKit
import ExpoModulesCore
import LocalAuthentication
import MistySessionEngine
import SafariServices
import Security
import UIKit
import UserNotifications

/// Passes requests to the sign-in engine in `packages/session`, handles Face ID / Touch ID /
/// passcode user-presence verification and hardware-backed ES256 `misty-record+jwt` signing,
/// and asks iOS for notifications and avatar cropping.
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

    /// Verifies Face ID / Touch ID with automatic device passcode fallback.
    AsyncFunction("authenticateUserPresence") { (reason: String, promise: Promise) in
      SessionModule.evaluatePresence(reason: reason) { result in
        switch result {
        case .success:
          promise.resolve(true)
        case .failure(let error):
          promise.reject(error)
        }
      }
    }

    /// Returns this phone's stable device ID and P-256 user-presence public key for `origin`.
    AsyncFunction("devicePresenceKey") { (origin: String) -> [String: Any] in
      let normalizedOrigin = try SessionModule.originOf(origin)
      let key = try SessionModule.presenceKey(for: normalizedOrigin)
      let publicInfo = try SessionModule.publicKeyInfo(from: key)
      let deviceId = try SessionModule.deviceIdentifier()
      return [
        "deviceId": deviceId,
        "jkt": publicInfo.thumbprint,
        "jwk": publicInfo.jwk,
      ]
    }

    /// Requires Face ID / passcode verification and signs a domain-separated `misty-record+jwt`
    /// JWS matching desktop `crates/session/signed_record.rs` and server `signed_record.go`.
    AsyncFunction("signRecordWithPresence") { (origin: String, domain: String, payloadJson: String, version: Int, reason: String, promise: Promise) in
      let trimmedDomain = domain.trimmingCharacters(in: .whitespacesAndNewlines)
      guard !trimmedDomain.isEmpty else {
        promise.reject(SigningFailed("Signed record domain is empty."))
        return
      }
      SessionModule.evaluatePresence(reason: reason) { authResult in
        switch authResult {
        case .failure(let error):
          promise.reject(error)
        case .success(let authContext):
          do {
            let normalizedOrigin = try SessionModule.originOf(origin)
            let signed = try SessionModule.signRecord(
              origin: normalizedOrigin,
              domain: trimmedDomain,
              payload: Data(payloadJson.utf8),
              version: version,
              authContext: authContext
            )
            promise.resolve(signed)
          } catch let error as Exception {
            promise.reject(error)
          } catch {
            promise.reject(SigningFailed(error.localizedDescription))
          }
        }
      }
    }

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

    /// Writes the middle of a picture as a PNG of this size.
    AsyncFunction("cropPicture") { (from: String, to: String, width: Int, height: Int) in
      guard let picture = UIImage(contentsOfFile: from), picture.size.width > 0, picture.size.height > 0 else { throw UnreadablePicture() }
      let format = UIGraphicsImageRendererFormat()
      format.scale = 1
      let size = CGSize(width: width, height: height)
      let scale = max(size.width / picture.size.width, size.height / picture.size.height)
      let shown = CGSize(width: picture.size.width * scale, height: picture.size.height * scale)
      let png = UIGraphicsImageRenderer(size: size, format: format).pngData { _ in
        picture.draw(in: CGRect(x: (size.width - shown.width) / 2, y: (size.height - shown.height) / 2, width: shown.width, height: shown.height))
      }
      try png.write(to: URL(fileURLWithPath: to), options: .atomic)
    }

    /// Shows a service's own page over the app. The app can't read what is typed there.
    AsyncFunction("openPage") { (address: String, promise: Promise) in
      guard let url = URL(string: address), url.scheme == "https" else { throw UnopenedPage() }
      try PageOverApp.shared.open(url) { promise.resolve(nil) }
    }.runOnQueue(.main)

    Function("closePage") { DispatchQueue.main.async { PageOverApp.shared.close() } }
  }

  private static let keychainService = "com.mistysys.mobile"
  private static let presenceTagPrefix = "com.mistysys.mobile.presence"
  private static let signedRecordType = "misty-record+jwt"

  private static let setUp: Void = {
    let defaults = UserDefaults.standard
    let installed = "misty.installed"
    // Before the phone's first unlock nothing kept can be read, which must not look like a new install.
    let readable = DispatchQueue.onMain { UIApplication.shared.isProtectedDataAvailable }
    let about: [String: Any] = [
      "version": Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "",
      "name": UIDevice.current.name,
      "fresh": readable && !defaults.bool(forKey: installed),
      "storageDir": SessionModule.folder,
    ]
    if let text = try? JSONSerialization.data(withJSONObject: about) { misty_session_set_up(String(decoding: text, as: UTF8.self)) }
    if readable { defaults.set(true, forKey: installed) }
  }()

  /// Misty's own folder on this phone. The Files app doesn't show it.
  private static let folder: String = {
    let support = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
    let folder = support.appendingPathComponent("misty-session", isDirectory: true)
    try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    return folder.path
  }()

  private static func evaluatePresence(reason: String, completion: @escaping (Result<LAContext, Exception>) -> Void) {
    let context = LAContext()
    let message = reason.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
      ? "Confirm it's you to continue in Misty."
      : reason
    var error: NSError?
    guard context.canEvaluatePolicy(.deviceOwnerAuthentication, error: &error) else {
      let detail = error?.localizedDescription ?? "Face ID, Touch ID, or a device passcode is required."
      completion(.failure(UserPresenceDenied(detail)))
      return
    }
    context.evaluatePolicy(.deviceOwnerAuthentication, localizedReason: message) { ok, evalError in
      if ok {
        completion(.success(context))
      } else {
        let detail = evalError?.localizedDescription ?? "Authentication was canceled."
        completion(.failure(UserPresenceDenied(detail)))
      }
    }
  }

  private static func originOf(_ raw: String) throws -> String {
    guard let components = URLComponents(string: raw),
          let scheme = components.scheme?.lowercased(),
          let host = components.host?.lowercased(),
          !host.isEmpty
    else {
      throw SigningFailed("Invalid server address for signing key.")
    }
    if let port = components.port {
      return "\(scheme)://\(host):\(port)"
    }
    return "\(scheme)://\(host)"
  }

  private static func deviceIdentifier() throws -> String {
    let query: [String: Any] = [
      kSecClass as String: kSecClassGenericPassword,
      kSecAttrService as String: keychainService,
      kSecAttrAccount as String: "device",
      kSecReturnData as String: true,
      kSecMatchLimit as String: kSecMatchLimitOne,
    ]
    var item: CFTypeRef?
    let status = SecItemCopyMatching(query as CFDictionary, &item)
    if status == errSecSuccess, let data = item as? Data, let existing = String(data: data, encoding: .utf8), existing.hasPrefix("dev_") {
      return existing
    }
    let created = "dev_\(UUID().uuidString.lowercased())"
    let store: [String: Any] = [
      kSecClass as String: kSecClassGenericPassword,
      kSecAttrService as String: keychainService,
      kSecAttrAccount as String: "device",
      kSecValueData as String: Data(created.utf8),
      kSecAttrAccessible as String: kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly,
    ]
    let addStatus = SecItemAdd(store as CFDictionary, nil)
    if addStatus != errSecSuccess && addStatus != errSecDuplicateItem {
      throw SigningFailed("Could not keep this device's identity (\(addStatus)).")
    }
    return created
  }

  private static func presenceKey(for origin: String, authContext: LAContext? = nil) throws -> SecKey {
    let tag = Data("\(presenceTagPrefix)\n\(origin)".utf8)
    var query: [String: Any] = [
      kSecClass as String: kSecClassKey,
      kSecAttrApplicationTag as String: tag,
      kSecAttrKeyClass as String: kSecAttrKeyClassPrivate,
      kSecReturnRef as String: true,
      kSecMatchLimit as String: kSecMatchLimitOne,
    ]
    #if !targetEnvironment(simulator)
    query[kSecAttrTokenID as String] = kSecAttrTokenIDSecureEnclave
    #endif
    if let authContext {
      query[kSecUseAuthenticationContext as String] = authContext
    }

    var found: CFTypeRef?
    let status = SecItemCopyMatching(query as CFDictionary, &found)
    if status == errSecSuccess, let key = found {
      return (key as! SecKey)
    }
    if status != errSecItemNotFound {
      throw SigningFailed("This phone's signing key couldn't be read (\(status)).")
    }

    var accessError: Unmanaged<CFError>?
    #if targetEnvironment(simulator)
    let flags: SecAccessControlCreateFlags = []
    #else
    let flags: SecAccessControlCreateFlags = [.privateKeyUsage, .userPresence]
    #endif
    guard let access = SecAccessControlCreateWithFlags(
      kCFAllocatorDefault,
      kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly,
      flags,
      &accessError
    ) else {
      throw SigningFailed("Could not configure hardware signing access control.")
    }

    let privateAttrs: [String: Any] = [
      kSecAttrIsPermanent as String: true,
      kSecAttrApplicationTag as String: tag,
      kSecAttrAccessControl as String: access,
    ]
    var attributes: [String: Any] = [
      kSecAttrKeyType as String: kSecAttrKeyTypeECSECPrimeRandom,
      kSecAttrKeySizeInBits as String: 256,
      kSecPrivateKeyAttrs as String: privateAttrs,
    ]
    #if !targetEnvironment(simulator)
    attributes[kSecAttrTokenID as String] = kSecAttrTokenIDSecureEnclave
    #endif
    if let authContext {
      attributes[kSecUseAuthenticationContext as String] = authContext
    }

    var createError: Unmanaged<CFError>?
    guard let created = SecKeyCreateRandomKey(attributes as CFDictionary, &createError) else {
      let msg = createError?.takeRetainedValue().localizedDescription ?? "Could not create hardware signing key."
      throw SigningFailed(msg)
    }
    return created
  }

  private struct PublicKeyInfo {
    let jwk: [String: String]
    let thumbprint: String
  }

  private static func publicKeyInfo(from privateKey: SecKey) throws -> PublicKeyInfo {
    guard let publicKey = SecKeyCopyPublicKey(privateKey) else {
      throw SigningFailed("Could not read public key.")
    }
    var exportError: Unmanaged<CFError>?
    guard let sec1 = SecKeyCopyExternalRepresentation(publicKey, &exportError) as Data?,
          sec1.count == 65, sec1[0] == 0x04
    else {
      throw SigningFailed("Unexpected public key representation.")
    }
    let x = base64Url(sec1.subdata(in: 1..<33))
    let y = base64Url(sec1.subdata(in: 33..<65))
    let canonical = "{\"crv\":\"P-256\",\"kty\":\"EC\",\"x\":\"\(x)\",\"y\":\"\(y)\"}"
    let digest = Data(SHA256.hash(data: Data(canonical.utf8)))
    let thumbprint = base64Url(digest)
    return PublicKeyInfo(
      jwk: ["kty": "EC", "crv": "P-256", "x": x, "y": y],
      thumbprint: thumbprint
    )
  }

  private static func signRecord(
    origin: String,
    domain: String,
    payload: Data,
    version: Int,
    authContext: LAContext
  ) throws -> [String: Any] {
    let privateKey = try presenceKey(for: origin, authContext: authContext)
    let publicInfo = try publicKeyInfo(from: privateKey)
    let issuedAt = Int(Date().timeIntervalSince1970)
    let payloadHash = base64Url(Data(SHA256.hash(data: payload)))

    let header: [String: Any] = [
      "typ": signedRecordType,
      "alg": "ES256",
      "jwk": publicInfo.jwk,
    ]
    var claims: [String: Any] = [
      "iat": issuedAt,
      "dom": domain,
      "psh": payloadHash,
    ]
    if version > 0 {
      claims["ver"] = version
    }

    let headerData = try JSONSerialization.data(withJSONObject: header, options: [.sortedKeys])
    let claimsData = try JSONSerialization.data(withJSONObject: claims, options: [.sortedKeys])
    let signingInput = "\(base64Url(headerData)).\(base64Url(claimsData))"

    var signError: Unmanaged<CFError>?
    guard let derSignature = SecKeyCreateSignature(
      privateKey,
      .ecdsaSignatureMessageX962SHA256,
      Data(signingInput.utf8) as CFData,
      &signError
    ) as Data? else {
      let msg = signError?.takeRetainedValue().localizedDescription ?? "Hardware signing failed."
      throw SigningFailed(msg)
    }

    let rawSignature = try derToRawES256(derSignature)
    let token = "\(signingInput).\(base64Url(rawSignature))"
    let deviceId = try deviceIdentifier()
    return [
      "signature": token,
      "signerDeviceId": deviceId,
      "signerJkt": publicInfo.thumbprint,
      "issuedAt": issuedAt,
    ]
  }

  /// Strictly converts an ASN.1 DER ECDSA signature into a 64-byte raw `(r || s)` IEEE P1363 signature.
  private static func derToRawES256(_ der: Data) throws -> Data {
    let bytes = [UInt8](der)
    guard bytes.count >= 8, bytes[0] == 0x30 else {
      throw SigningFailed("Invalid DER signature header.")
    }
    let seqLen = Int(bytes[1])
    guard seqLen < 0x80, bytes.count == seqLen + 2 else {
      throw SigningFailed("Invalid DER signature length.")
    }
    var idx = 2
    func readInt() throws -> [UInt8] {
      guard idx + 2 <= bytes.count, bytes[idx] == 0x02 else {
        throw SigningFailed("Invalid DER integer marker.")
      }
      let len = Int(bytes[idx + 1])
      idx += 2
      guard len > 0, len <= 33, idx + len <= bytes.count else {
        throw SigningFailed("Invalid DER integer length.")
      }
      var slice = Array(bytes[idx..<(idx + len)])
      idx += len
      if slice[0] == 0x00 {
        guard slice.count > 1, (slice[1] & 0x80) != 0 else {
          throw SigningFailed("Non-canonical DER integer.")
        }
        slice.removeFirst()
      } else if (slice[0] & 0x80) != 0 {
        throw SigningFailed("Negative DER integer.")
      }
      guard !slice.isEmpty, slice.count <= 32 else {
        throw SigningFailed("DER integer exceeds 32 bytes.")
      }
      return Array(repeating: 0, count: 32 - slice.count) + slice
    }

    let r = try readInt()
    let s = try readInt()
    guard idx == bytes.count else {
      throw SigningFailed("Trailing bytes in DER signature.")
    }
    return Data(r + s)
  }

  private static func base64Url(_ data: Data) -> String {
    data.base64EncodedString()
      .replacingOccurrences(of: "+", with: "-")
      .replacingOccurrences(of: "/", with: "_")
      .replacingOccurrences(of: "=", with: "")
  }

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

/// One page of the system's browser over the app.
private final class PageOverApp: NSObject, SFSafariViewControllerDelegate {
  static let shared = PageOverApp()
  private var page: SFSafariViewController?
  private var closed: (() -> Void)?

  func open(_ url: URL, closed: @escaping () -> Void) throws {
    close()
    let windows = UIApplication.shared.connectedScenes.compactMap { ($0 as? UIWindowScene)?.windows.first { $0.isKeyWindow } }
    guard var top = windows.first?.rootViewController else { throw UnopenedPage() }
    while let next = top.presentedViewController, !next.isBeingDismissed { top = next }
    let page = SFSafariViewController(url: url)
    page.dismissButtonStyle = .cancel
    page.delegate = self
    // A page that is pulled down doesn't say so, unlike one that ends with its button.
    page.isModalInPresentation = true
    self.page = page
    self.closed = closed
    top.present(page, animated: true)
  }

  func close() {
    page?.dismiss(animated: true)
    ended()
  }

  func safariViewControllerDidFinish(_ controller: SFSafariViewController) {
    if controller === page { ended() }
  }

  private func ended() {
    page = nil
    closed?()
    closed = nil
  }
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

private final class UnopenedPage: Exception, @unchecked Sendable {
  override var reason: String { "The page couldn't be opened. Try again." }
}

private final class UserPresenceDenied: Exception, @unchecked Sendable {
  private let detail: String
  init(_ detail: String) {
    self.detail = detail
    super.init()
  }
  override var reason: String { detail }
}

private final class SigningFailed: Exception, @unchecked Sendable {
  private let detail: String
  init(_ detail: String) {
    self.detail = detail
    super.init()
  }
  override var reason: String { detail }
}
