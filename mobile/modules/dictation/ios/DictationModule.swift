import AVFoundation
import ExpoModulesCore
import Speech

/// Writes down what is said. iOS does it on the phone, and where it can't, Misty doesn't dictate: the sound never leaves the phone.
public class DictationModule: Module {
  private var listener: Listener?

  public func definition() -> ModuleDefinition {
    Name("MistyDictation")
    Events("heard", "ended")

    AsyncFunction("start") { (promise: Promise) in
      SFSpeechRecognizer.requestAuthorization { speech in
        askForMicrophone { microphone in
          DispatchQueue.main.async {
            guard speech == .authorized else { return promise.reject(NoDictation("Misty can't take dictation. Allow speech recognition in this phone's settings, then try again.")) }
            guard microphone else { return promise.reject(NoDictation("Misty can't use the microphone. Allow it in this phone's settings, then try again.")) }
            self.listener?.cancel()
            do {
              let listener = try Listener(
                heard: { [weak self] in self?.sendEvent("heard", ["words": $0]) },
                ended: { [weak self] words, problem in
                  self?.listener = nil
                  self?.sendEvent("ended", ["words": words, "problem": problem as Any])
                })
              self.listener = listener
              promise.resolve()
            } catch let refusal as NoDictation {
              promise.reject(refusal)
            } catch {
              promise.reject(NoDictation("The microphone couldn't be started. Another app may be using it."))
            }
          }
        }
      }
    }

    Function("finish") { DispatchQueue.main.async { self.listener?.finish() } }
    Function("cancel") {
      DispatchQueue.main.async {
        self.listener?.cancel()
        self.listener = nil
      }
    }
    OnDestroy { DispatchQueue.main.async { self.listener?.cancel() } }
  }
}

func askForMicrophone(_ then: @escaping (Bool) -> Void) {
  if #available(iOS 17.0, *) { AVAudioApplication.requestRecordPermission(completionHandler: then) } else { AVAudioSession.sharedInstance().requestRecordPermission(then) }
}

/// One dictation. Only used on the main thread.
private final class Listener {
  private let engine = AVAudioEngine()
  private let request = SFSpeechAudioBufferRecognitionRequest()
  private let ended: (String, String?) -> Void
  private var task: SFSpeechRecognitionTask?
  /// What was said before the last pause. After one, iOS can start its text over.
  private var before = ""
  private var now = ""
  private var paused = false
  private var finishing = false
  private var over = false
  private var interruption: NSObjectProtocol?

  init(heard: @escaping (String) -> Void, ended: @escaping (String, String?) -> Void) throws {
    self.ended = ended
    guard let recognizer = SFSpeechRecognizer(), recognizer.isAvailable, recognizer.supportsOnDeviceRecognition else {
      throw NoDictation("This phone can't write down its language by itself yet. The microphone on the keyboard may still work.")
    }
    request.requiresOnDeviceRecognition = true
    request.shouldReportPartialResults = true
    request.addsPunctuation = true
    request.taskHint = .dictation
    let session = AVAudioSession.sharedInstance()
    try session.setCategory(.record, mode: .measurement, options: .duckOthers)
    try session.setActive(true, options: .notifyOthersOnDeactivation)
    do {
      let input = engine.inputNode
      let format = input.outputFormat(forBus: 0)
      guard format.sampleRate > 0, format.channelCount > 0 else { throw NoDictation("No microphone was found.") }
      input.installTap(onBus: 0, bufferSize: 2048, format: format) { [request] buffer, _ in request.append(buffer) }
      engine.prepare()
      try engine.start()
    } catch {
      stopListening()
      throw error
    }
    task = recognizer.recognitionTask(with: request) { [weak self] result, error in
      DispatchQueue.main.async { self?.told(result, error, heard) }
    }
    // A call or an alarm took the microphone, so what was said until then is kept.
    interruption = NotificationCenter.default.addObserver(forName: AVAudioSession.interruptionNotification, object: nil, queue: .main) { [weak self] _ in self?.finish() }
  }

  private var words: String { [before, now].filter { !$0.isEmpty }.joined(separator: " ") }

  private func told(_ result: SFSpeechRecognitionResult?, _ error: Error?, _ heard: (String) -> Void) {
    guard !over else { return }
    if let result {
      let next = result.bestTranscription.formattedString
      if !next.isEmpty {
        if paused, !next.lowercased().hasPrefix(now.prefix(8).lowercased()) { before = words }
        now = next
        paused = result.speechRecognitionMetadata != nil
        heard(words)
      }
      if result.isFinal { end(nil) }
    } else if error != nil {
      // Silence ends with an error too, and is no problem once the person is done.
      end(words.isEmpty && !finishing ? "Nothing was heard. Try again." : nil)
    }
  }

  func finish() {
    guard !over, !finishing else { return }
    finishing = true
    stopListening()
    request.endAudio()
    // iOS doesn't always send a last answer.
    DispatchQueue.main.asyncAfter(deadline: .now() + 3) { [weak self] in self?.end(nil) }
  }

  func cancel() {
    guard !over else { return }
    over = true
    task?.cancel()
    stopListening()
  }

  private func end(_ problem: String?) {
    guard !over else { return }
    over = true
    task?.cancel()
    stopListening()
    ended(words, problem)
  }

  private func stopListening() {
    if let interruption { NotificationCenter.default.removeObserver(interruption) }
    interruption = nil
    engine.stop()
    engine.inputNode.removeTap(onBus: 0)
    try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
  }
}

private final class NoDictation: Exception, @unchecked Sendable {
  private let said: String
  init(_ said: String) {
    self.said = said
    super.init()
  }
  override var reason: String { said }
}
