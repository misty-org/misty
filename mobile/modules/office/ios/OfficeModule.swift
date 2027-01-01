import ExpoModulesCore
import MistyOfficeEngine
import PDFKit

/// Passes requests to the shared Rust engines, and draws PDF pages with the system's own reader.
/// Nothing is decided here: what a request means is in `desktop/src-tauri/crates/misty-office`.
public class OfficeModule: Module {
  // One queue, so a page is never drawn while an edit is changing it.
  private let queue = DispatchQueue(label: "com.mistysys.office", qos: .userInitiated)

  public func definition() -> ModuleDefinition {
    Name("MistyOffice")

    AsyncFunction("call") { (ask: String) -> String in
      guard let answer = misty_office_call(ask) else { return #"{"error":"The engine didn't answer."}"# }
      defer { misty_office_free(answer) }
      return String(cString: answer)
    }.runOnQueue(queue)

    /// Each page's width and height in points.
    AsyncFunction("pdfPages") { (path: String) -> [[Double]] in
      let pdf = try OfficeModule.pdf(at: path)
      return (0..<pdf.pageCount).compactMap { index in
        guard let page = pdf.page(at: index) else { return nil }
        let size = OfficeModule.size(of: page)
        return [size.width, size.height]
      }
    }.runOnQueue(queue)

    AsyncFunction("drawPdfPage") { (path: String, index: Int, width: Double, to: String) in
      guard let page = try OfficeModule.pdf(at: path).page(at: index) else { throw UnreadablePDF() }
      let size = OfficeModule.size(of: page)
      let format = UIGraphicsImageRendererFormat()
      format.scale = 1
      format.opaque = true
      let shown = CGSize(width: width, height: (width * size.height / max(size.width, 1)).rounded())
      let picture = UIGraphicsImageRenderer(size: shown, format: format).jpegData(withCompressionQuality: 0.92) { context in
        UIColor.white.setFill()
        context.fill(CGRect(origin: .zero, size: shown))
        context.cgContext.translateBy(x: 0, y: shown.height)
        context.cgContext.scaleBy(x: shown.width / size.width, y: -shown.height / size.height)
        page.draw(with: .cropBox, to: context.cgContext)
      }
      try picture.write(to: URL(fileURLWithPath: to), options: .atomic)
    }.runOnQueue(queue)
  }

  private static func pdf(at path: String) throws -> PDFDocument {
    guard let pdf = PDFDocument(url: URL(fileURLWithPath: path)), !pdf.isLocked else { throw UnreadablePDF() }
    return pdf
  }

  /// The page as it is read, which a quarter turn makes wide.
  private static func size(of page: PDFPage) -> CGSize {
    let box = page.bounds(for: .cropBox).size
    return page.rotation % 180 == 0 ? box : CGSize(width: box.height, height: box.width)
  }
}

private final class UnreadablePDF: Exception, @unchecked Sendable {
  override var reason: String { "This PDF couldn't be read." }
}
