import CoreImage
import CoreMedia
import Foundation
import ImageIO

/// Writes pictures to the socket the call listens on. Each goes as one HTTP message with a JPEG in it, which is what the
/// call's video part reads.
final class PictureSender {
  private let path: String
  /// Called once when it is over from the other side. True if anything was shared.
  private let ended: (Bool) -> Void
  private let queue = DispatchQueue(label: "misty.screen", qos: .userInitiated)
  private let images = CIContext(options: [.cacheIntermediates: false])
  private let lock = NSLock()
  private var socket: Int32 = -1
  private var hangUp: DispatchSourceRead?
  private var busy = false
  private var over = false

  init(path: String, ended: @escaping (Bool) -> Void) {
    self.path = path
    self.ended = ended
  }

  /// The call opens its end once it hears that recording began, so this tries for a while.
  func connect(tries: Int = 50) {
    queue.async { [self] in
      guard !over else { return }
      if open() { return watch() }
      guard tries > 1 else { return finish(shared: false) }
      queue.asyncAfter(deadline: .now() + 0.2) { self.connect(tries: tries - 1) }
    }
  }

  func close() {
    queue.async { [self] in
      over = true
      drop()
    }
  }

  /// Leaves out what comes while the picture before is still on its way: iOS ends this for using too much memory.
  func send(_ sample: CMSampleBuffer) {
    guard let buffer = CMSampleBufferGetImageBuffer(sample), take() else { return }
    let turned = (CMGetAttachment(sample, key: "RPVideoSampleOrientation" as CFString, attachmentModeOut: nil) as? NSNumber)?.uint32Value ?? 1
    queue.async { [self] in
      defer { free() }
      guard socket >= 0, let message = Self.message(buffer, turned: turned, images: images) else { return }
      if !write(message) { finish(shared: true) }
    }
  }

  /// Half as wide and high as the screen, which has more points than a call ever sends.
  static func message(_ buffer: CVPixelBuffer, turned: UInt32, images: CIContext) -> Data? {
    let half = CIImage(cvPixelBuffer: buffer).transformed(by: CGAffineTransform(scaleX: 0.5, y: 0.5))
    let quality = [kCGImageDestinationLossyCompressionQuality as CIImageRepresentationOption: 0.8]
    guard let jpeg = images.jpegRepresentation(of: half, colorSpace: CGColorSpaceCreateDeviceRGB(), options: quality) else { return nil }
    let head = [
      "HTTP/1.1 200 OK",
      "Content-Length: \(jpeg.count)",
      "Buffer-Width: \(CVPixelBufferGetWidth(buffer) / 2)",
      "Buffer-Height: \(CVPixelBufferGetHeight(buffer) / 2)",
      "Buffer-Orientation: \(turned)",
    ]
    return Data((head.joined(separator: "\r\n") + "\r\n\r\n").utf8) + jpeg
  }

  private func take() -> Bool {
    lock.lock()
    defer { lock.unlock() }
    guard !busy else { return false }
    busy = true
    return true
  }

  private func free() {
    lock.lock()
    busy = false
    lock.unlock()
  }

  private func open() -> Bool {
    let made = Darwin.socket(AF_UNIX, SOCK_STREAM, 0)
    guard made >= 0 else { return false }
    var quiet: Int32 = 1
    setsockopt(made, SOL_SOCKET, SO_NOSIGPIPE, &quiet, socklen_t(MemoryLayout<Int32>.size))
    var address = sockaddr_un()
    address.sun_family = sa_family_t(AF_UNIX)
    let fits = path.withCString { text in
      withUnsafeMutableBytes(of: &address.sun_path) { room in
        guard strlen(text) < room.count else { return false }
        strcpy(room.baseAddress!.assumingMemoryBound(to: CChar.self), text)
        return true
      }
    }
    let joined = fits && withUnsafePointer(to: &address) {
      $0.withMemoryRebound(to: sockaddr.self, capacity: 1) { Darwin.connect(made, $0, socklen_t(MemoryLayout<sockaddr_un>.size)) == 0 }
    }
    guard joined else {
      Darwin.close(made)
      return false
    }
    socket = made
    return true
  }

  /// Nothing is ever read from the call, so being able to read means it hung up. A still screen sends no pictures that
  /// would show it.
  private func watch() {
    let source = DispatchSource.makeReadSource(fileDescriptor: socket, queue: queue)
    source.setEventHandler { [weak self] in
      guard let self, self.socket >= 0 else { return }
      var byte: UInt8 = 0
      if recv(self.socket, &byte, 1, MSG_DONTWAIT) == 0 { self.finish(shared: true) }
    }
    let open = socket
    source.setCancelHandler { Darwin.close(open) }
    hangUp = source
    source.resume()
  }

  private func write(_ data: Data) -> Bool {
    data.withUnsafeBytes { bytes in
      var at = 0
      while at < bytes.count {
        let sent = Darwin.send(socket, bytes.baseAddress! + at, bytes.count - at, 0)
        if sent < 0 && errno == EINTR { continue }
        guard sent > 0 else { return false }
        at += sent
      }
      return true
    }
  }

  private func finish(shared: Bool) {
    guard !over else { return }
    over = true
    drop()
    ended(shared)
  }

  private func drop() {
    socket = -1
    hangUp?.cancel()
    hangUp = nil
  }
}
