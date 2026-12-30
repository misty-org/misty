import AVFoundation
import ExpoModulesCore
import UIKit

/// Scans QR codes on-device using AVFoundation. Camera frames never leave the device.
public class QrScannerModule: Module {
  private weak var presentedController: QrScannerViewController?
  private var activePromise: Promise?

  public func definition() -> ModuleDefinition {
    Name("MistyQrScanner")

    AsyncFunction("scan") { (promise: Promise) in
      if self.activePromise != nil {
        promise.reject(ScanFailed("A QR scan is already open."))
        return
      }
      self.checkCameraAccess { result in
        DispatchQueue.main.async {
          switch result {
          case .failure(let error):
            promise.reject(error)
          case .success:
            self.presentScanner(promise: promise)
          }
        }
      }
    }

    OnDestroy {
      DispatchQueue.main.async {
        self.presentedController?.dismiss(animated: false)
        self.presentedController = nil
        if let pending = self.activePromise {
          self.activePromise = nil
          pending.resolve(nil)
        }
      }
    }
  }

  private func checkCameraAccess(completion: @escaping (Result<Void, Exception>) -> Void) {
    switch AVCaptureDevice.authorizationStatus(for: .video) {
    case .authorized:
      completion(.success(()))
    case .notDetermined:
      AVCaptureDevice.requestAccess(for: .video) { granted in
        if granted {
          completion(.success(()))
        } else {
          completion(.failure(CameraPermissionDenied()))
        }
      }
    case .denied, .restricted:
      completion(.failure(CameraPermissionDenied()))
    @unknown default:
      completion(.failure(CameraPermissionDenied()))
    }
  }

  private func presentScanner(promise: Promise) {
    guard AVCaptureDevice.default(.builtInWideAngleCamera, for: .video, position: .back) != nil
      || AVCaptureDevice.default(for: .video) != nil
    else {
      promise.reject(CameraUnavailable())
      return
    }
    guard let host = Self.topViewController() else {
      promise.reject(ScanFailed("Misty isn't ready to open the camera. Try again."))
      return
    }

    activePromise = promise
    let controller = QrScannerViewController { [weak self] outcome in
      guard let self else { return }
      self.presentedController = nil
      guard let pending = self.activePromise else { return }
      self.activePromise = nil
      switch outcome {
      case .scanned(let value):
        pending.resolve(value)
      case .cancelled:
        pending.resolve(nil)
      case .failed(let error):
        pending.reject(error)
      }
    }
    controller.modalPresentationStyle = .fullScreen
    presentedController = controller
    host.present(controller, animated: true)
  }

  private static func topViewController() -> UIViewController? {
    let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
    let window = scenes
      .first(where: { $0.activationState == .foregroundActive })?
      .windows.first(where: { $0.isKeyWindow })
      ?? scenes.flatMap(\.windows).first(where: { $0.isKeyWindow })
    var top = window?.rootViewController
    while let presented = top?.presentedViewController {
      top = presented
    }
    return top
  }
}

private enum ScanOutcome {
  case scanned(String)
  case cancelled
  case failed(Exception)
}

private final class QrScannerViewController: UIViewController, AVCaptureMetadataOutputObjectsDelegate {
  private let session = AVCaptureSession()
  private let sessionQueue = DispatchQueue(label: "com.mistysys.qrscanner.session")
  private var previewLayer: AVCaptureVideoPreviewLayer?
  private let reticleMaskLayer = CAShapeLayer()
  private let reticleBorderLayer = CAShapeLayer()
  private let titleLabel = UILabel()
  private let hintLabel = UILabel()
  private let cancelButton = UIButton(type: .system)
  private var onFinish: ((ScanOutcome) -> Void)?
  private var finished = false

  init(onFinish: @escaping (ScanOutcome) -> Void) {
    self.onFinish = onFinish
    super.init(nibName: nil, bundle: nil)
  }

  @available(*, unavailable)
  required init?(coder: NSCoder) {
    fatalError("init(coder:) is not supported")
  }

  override var preferredStatusBarStyle: UIStatusBarStyle { .lightContent }

  override func viewDidLoad() {
    super.viewDidLoad()
    view.backgroundColor = .black
    setupPreview()
    setupOverlay()
    configureSession()
  }

  override func viewDidLayoutSubviews() {
    super.viewDidLayoutSubviews()
    previewLayer?.frame = view.bounds
    updatePreviewOrientation()
    updateReticleLayout()
  }

  override func viewWillDisappear(_ animated: Bool) {
    super.viewWillDisappear(animated)
    stopSession()
  }

  override func viewDidDisappear(_ animated: Bool) {
    super.viewDidDisappear(animated)
    if isBeingDismissed && !finished {
      finish(.cancelled, dismiss: false)
    }
  }

  private func setupPreview() {
    let preview = AVCaptureVideoPreviewLayer(session: session)
    preview.videoGravity = .resizeAspectFill
    preview.frame = view.bounds
    view.layer.addSublayer(preview)
    previewLayer = preview
  }

  private func setupOverlay() {
    reticleMaskLayer.fillRule = .evenOdd
    reticleMaskLayer.fillColor = UIColor.black.withAlphaComponent(0.55).cgColor
    view.layer.addSublayer(reticleMaskLayer)

    reticleBorderLayer.fillColor = UIColor.clear.cgColor
    reticleBorderLayer.strokeColor = UIColor.white.withAlphaComponent(0.9).cgColor
    reticleBorderLayer.lineWidth = 2.5
    view.layer.addSublayer(reticleBorderLayer)

    titleLabel.text = "Scan QR code"
    titleLabel.textColor = .white
    titleLabel.font = .systemFont(ofSize: 20, weight: .semibold)
    titleLabel.textAlignment = .center
    titleLabel.translatesAutoresizingMaskIntoConstraints = false

    hintLabel.text = "Point your camera at the QR code in Misty on your computer."
    hintLabel.textColor = UIColor.white.withAlphaComponent(0.85)
    hintLabel.font = .systemFont(ofSize: 15, weight: .regular)
    hintLabel.textAlignment = .center
    hintLabel.numberOfLines = 0
    hintLabel.translatesAutoresizingMaskIntoConstraints = false

    var config = UIButton.Configuration.filled()
    config.title = "Cancel"
    config.baseBackgroundColor = UIColor.white.withAlphaComponent(0.18)
    config.baseForegroundColor = .white
    config.cornerStyle = .capsule
    config.contentInsets = NSDirectionalEdgeInsets(top: 10, leading: 22, bottom: 10, trailing: 22)
    cancelButton.configuration = config
    cancelButton.accessibilityLabel = "Cancel QR code scan"
    cancelButton.addTarget(self, action: #selector(handleCancel), for: .touchUpInside)
    cancelButton.translatesAutoresizingMaskIntoConstraints = false

    view.addSubview(titleLabel)
    view.addSubview(hintLabel)
    view.addSubview(cancelButton)

    NSLayoutConstraint.activate([
      titleLabel.topAnchor.constraint(equalTo: view.safeAreaLayoutGuide.topAnchor, constant: 24),
      titleLabel.leadingAnchor.constraint(equalTo: view.safeAreaLayoutGuide.leadingAnchor, constant: 24),
      titleLabel.trailingAnchor.constraint(equalTo: view.safeAreaLayoutGuide.trailingAnchor, constant: -24),

      hintLabel.topAnchor.constraint(equalTo: titleLabel.bottomAnchor, constant: 8),
      hintLabel.leadingAnchor.constraint(equalTo: view.safeAreaLayoutGuide.leadingAnchor, constant: 28),
      hintLabel.trailingAnchor.constraint(equalTo: view.safeAreaLayoutGuide.trailingAnchor, constant: -28),

      cancelButton.bottomAnchor.constraint(equalTo: view.safeAreaLayoutGuide.bottomAnchor, constant: -28),
      cancelButton.centerXAnchor.constraint(equalTo: view.centerXAnchor),
    ])
  }

  private func updateReticleLayout() {
    let bounds = view.bounds
    let side = min(bounds.width, bounds.height) * 0.66
    let reticleRect = CGRect(
      x: (bounds.width - side) / 2,
      y: (bounds.height - side) / 2,
      width: side,
      height: side
    )
    let cutout = UIBezierPath(rect: bounds)
    let windowPath = UIBezierPath(roundedRect: reticleRect, cornerRadius: 18)
    cutout.append(windowPath)
    reticleMaskLayer.path = cutout.cgPath
    reticleBorderLayer.path = windowPath.cgPath
  }

  private func updatePreviewOrientation() {
    guard let connection = previewLayer?.connection else { return }
    let interfaceOrientation = view.window?.windowScene?.interfaceOrientation ?? .portrait
    if #available(iOS 17.0, *) {
      let angle: CGFloat
      switch interfaceOrientation {
      case .landscapeLeft: angle = 180
      case .landscapeRight: angle = 0
      case .portraitUpsideDown: angle = 270
      default: angle = 90
      }
      if connection.isVideoRotationAngleSupported(angle) {
        connection.videoRotationAngle = angle
      }
    } else if connection.isVideoOrientationSupported {
      switch interfaceOrientation {
      case .landscapeLeft: connection.videoOrientation = .landscapeLeft
      case .landscapeRight: connection.videoOrientation = .landscapeRight
      case .portraitUpsideDown: connection.videoOrientation = .portraitUpsideDown
      default: connection.videoOrientation = .portrait
      }
    }
  }

  private func configureSession() {
    sessionQueue.async { [weak self] in
      guard let self else { return }
      guard let device = AVCaptureDevice.default(.builtInWideAngleCamera, for: .video, position: .back)
        ?? AVCaptureDevice.default(for: .video)
      else {
        DispatchQueue.main.async {
          self.finish(.failed(CameraUnavailable()), dismiss: true)
        }
        return
      }

      self.session.beginConfiguration()
      do {
        let input = try AVCaptureDeviceInput(device: device)
        guard self.session.canAddInput(input) else {
          self.session.commitConfiguration()
          DispatchQueue.main.async {
            self.finish(.failed(CameraUnavailable()), dismiss: true)
          }
          return
        }
        self.session.addInput(input)

        let output = AVCaptureMetadataOutput()
        guard self.session.canAddOutput(output) else {
          self.session.commitConfiguration()
          DispatchQueue.main.async {
            self.finish(.failed(ScanFailed("Could not start QR detection on this camera.")), dismiss: true)
          }
          return
        }
        self.session.addOutput(output)
        output.setMetadataObjectsDelegate(self, queue: .main)
        if output.availableMetadataObjectTypes.contains(.qr) {
          output.metadataObjectTypes = [.qr]
        } else {
          self.session.commitConfiguration()
          DispatchQueue.main.async {
            self.finish(.failed(ScanFailed("QR scanning is not supported by this camera.")), dismiss: true)
          }
          return
        }
        self.session.commitConfiguration()
        self.session.startRunning()
      } catch {
        self.session.commitConfiguration()
        DispatchQueue.main.async {
          self.finish(.failed(ScanFailed("Could not start the camera. Another app may be using it.")), dismiss: true)
        }
      }
    }
  }

  private func stopSession() {
    sessionQueue.async { [weak self] in
      guard let self, self.session.isRunning else { return }
      self.session.stopRunning()
    }
  }

  func metadataOutput(
    _ output: AVCaptureMetadataOutput,
    didOutput metadataObjects: [AVMetadataObject],
    from connection: AVCaptureConnection
  ) {
    guard !finished else { return }
    for object in metadataObjects {
      guard let readable = object as? AVMetadataMachineReadableCodeObject,
            readable.type == .qr,
            let value = readable.stringValue?.trimmingCharacters(in: .whitespacesAndNewlines),
            !value.isEmpty
      else { continue }
      let feedback = UINotificationFeedbackGenerator()
      feedback.notificationOccurred(.success)
      finish(.scanned(value), dismiss: true)
      return
    }
  }

  @objc private func handleCancel() {
    finish(.cancelled, dismiss: true)
  }

  private func finish(_ outcome: ScanOutcome, dismiss shouldDismiss: Bool) {
    guard !finished else { return }
    finished = true
    stopSession()
    let callback = onFinish
    onFinish = nil
    if shouldDismiss, presentingViewController != nil {
      dismiss(animated: true) {
        callback?(outcome)
      }
    } else {
      callback?(outcome)
    }
  }
}

private final class CameraPermissionDenied: Exception, @unchecked Sendable {
  override var code: String { "ERR_CAMERA_DENIED" }
  override var reason: String { "Camera access is off. Allow camera access in Settings, or enter the pairing code below." }
}

private final class CameraUnavailable: Exception, @unchecked Sendable {
  override var code: String { "ERR_CAMERA_UNAVAILABLE" }
  override var reason: String { "No camera is available on this device. Enter or paste the pairing code below." }
}

private final class ScanFailed: Exception, @unchecked Sendable {
  private let message: String
  init(_ message: String) {
    self.message = message
    super.init()
  }
  override var code: String { "ERR_QR_SCAN_FAILED" }
  override var reason: String { message }
}
