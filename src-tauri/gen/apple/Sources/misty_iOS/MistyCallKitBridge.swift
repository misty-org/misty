import AVFoundation
import CallKit
import Foundation

/// Reports active Misty voice/video calls to iOS CallKit so audio stays alive
/// in the background and integrates with lock-screen / Bluetooth call controls.
@objc(MistyCallKitBridge)
public final class MistyCallKitBridge: NSObject, CXProviderDelegate {
    public static let shared = MistyCallKitBridge()

    private let provider: CXProvider
    private let controller = CXCallController()
    private let queue = DispatchQueue(label: "com.mistysys.mobile.callkit")
    private var uuidsByCallId: [String: UUID] = [:]

    private override init() {
        let config = CXProviderConfiguration()
        config.supportsVideo = true
        config.maximumCallsPerCallGroup = 1
        config.supportedHandleTypes = [.generic]
        self.provider = CXProvider(configuration: config)
        super.init()
        self.provider.setDelegate(self, queue: queue)
    }

    @objc(reportAction:callId:title:hasVideo:)
    public static func reportAction(
        _ action: NSString,
        callId: NSString,
        title: NSString,
        hasVideo: Bool
    ) {
        shared.handle(
            action: action as String,
            callId: callId as String,
            title: title as String,
            hasVideo: hasVideo
        )
    }

    private func handle(action: String, callId: String, title: String, hasVideo: Bool) {
        queue.async { [weak self] in
            guard let self else { return }
            switch action {
            case "start":
                let uuid = self.uuidsByCallId[callId] ?? UUID()
                self.uuidsByCallId[callId] = uuid
                let handle = CXHandle(type: .generic, value: title.isEmpty ? "Misty Call" : title)
                let startAction = CXStartCallAction(call: uuid, handle: handle)
                startAction.isVideo = hasVideo
                startAction.contactIdentifier = title
                let transaction = CXTransaction(action: startAction)
                self.controller.request(transaction) { _ in
                    let update = CXCallUpdate()
                    update.localizedCallerName = title.isEmpty ? "Misty Call" : title
                    update.hasVideo = hasVideo
                    self.provider.reportCall(with: uuid, updated: update)
                    self.provider.reportOutgoingCall(with: uuid, startedConnectingAt: Date())
                }

            case "connected":
                guard let uuid = self.uuidsByCallId[callId] else { return }
                self.provider.reportOutgoingCall(with: uuid, connectedAt: Date())

            case "ended":
                guard let uuid = self.uuidsByCallId.removeValue(forKey: callId) else { return }
                let endAction = CXEndCallAction(call: uuid)
                self.controller.request(CXTransaction(action: endAction)) { _ in
                    self.provider.reportCall(with: uuid, endedAt: Date(), reason: .remoteEnded)
                }

            default:
                break
            }
        }
    }

    // MARK: - CXProviderDelegate

    public func providerDidReset(_ provider: CXProvider) {
        uuidsByCallId.removeAll()
    }

    public func provider(_ provider: CXProvider, perform action: CXStartCallAction) {
        configureAudioSession()
        action.fulfill()
    }

    public func provider(_ provider: CXProvider, perform action: CXEndCallAction) {
        action.fulfill()
    }

    public func provider(_ provider: CXProvider, didActivate audioSession: AVAudioSession) {
        configureAudioSession()
    }

    private func configureAudioSession() {
        let session = AVAudioSession.sharedInstance()
        try? session.setCategory(
            .playAndRecord,
            mode: .voiceChat,
            options: [.allowBluetoothHFP, .defaultToSpeaker]
        )
        try? session.setActive(true)
    }
}
