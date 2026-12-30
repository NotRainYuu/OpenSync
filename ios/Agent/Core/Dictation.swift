import AVFoundation
import Speech

/// 按住或点一下话筒说话，边说边出字。用系统自带的语音识别
@MainActor @Observable
final class Dictation {
    private(set) var isRunning = false
    /// 到目前为止听到的话
    private(set) var text = ""
    /// 0 到 1 的音量，给波形用
    private(set) var level: Double = 0
    /// 不能用时的原因，可以直接显示
    var problem: String?

    private let engine = AVAudioEngine()
    private var request: SFSpeechAudioBufferRecognitionRequest?
    private var task: SFSpeechRecognitionTask?

    func start() async {
        guard !isRunning else { return }
        problem = nil
        text = ""
        guard await Self.allowed() else {
            problem = "没有麦克风或语音识别的权限，去「设置」里打开。"
            return
        }
        let preferred = Locale.preferredLanguages.first.map(Locale.init(identifier:)) ?? Locale(identifier: "zh-CN")
        guard let recognizer = SFSpeechRecognizer(locale: preferred) ?? SFSpeechRecognizer(locale: Locale(identifier: "zh-CN")),
            recognizer.isAvailable
        else {
            problem = "语音识别现在用不了，先打字吧。"
            return
        }
        do {
            let audio = AVAudioSession.sharedInstance()
            try audio.setCategory(.record, mode: .measurement, options: .duckOthers)
            try audio.setActive(true, options: .notifyOthersOnDeactivation)
            let r = SFSpeechAudioBufferRecognitionRequest()
            r.shouldReportPartialResults = true
            r.addsPunctuation = true
            if recognizer.supportsOnDeviceRecognition { r.requiresOnDeviceRecognition = true }
            request = r
            let node = engine.inputNode
            let format = node.outputFormat(forBus: 0)
            guard format.sampleRate > 0 else { throw APIError(code: "mic", message: "") }
            node.installTap(onBus: 0, bufferSize: 1024, format: format) { [weak self] buffer, _ in
                r.append(buffer)
                let v = Self.loudness(buffer)
                Task { @MainActor in self?.level = v }
            }
            engine.prepare()
            try engine.start()
            isRunning = true
            task = recognizer.recognitionTask(with: r) { [weak self] result, error in
                let heard = result?.bestTranscription.formattedString
                let ended = error != nil || (result?.isFinal ?? false)
                Task { @MainActor in
                    guard let self else { return }
                    if let heard, self.isRunning || !heard.isEmpty { self.text = heard }
                    if ended { self.stop() }
                }
            }
        } catch {
            stop()
            problem = "麦克风打不开，可能有别的 App 在用。"
        }
    }

    func stop() {
        guard isRunning || engine.isRunning else { return }
        engine.stop()
        engine.inputNode.removeTap(onBus: 0)
        request?.endAudio()
        task?.finish()
        request = nil
        task = nil
        isRunning = false
        level = 0
        try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
    }

    private nonisolated static func allowed() async -> Bool {
        let speech = await withCheckedContinuation { k in SFSpeechRecognizer.requestAuthorization { k.resume(returning: $0 == .authorized) } }
        guard speech else { return false }
        return await AVAudioApplication.requestRecordPermission()
    }

    private nonisolated static func loudness(_ b: AVAudioPCMBuffer) -> Double {
        guard let ch = b.floatChannelData?[0], b.frameLength > 0 else { return 0 }
        var sum: Float = 0
        for i in 0..<Int(b.frameLength) { sum += ch[i] * ch[i] }
        let db = 20 * log10(max(sqrt(sum / Float(b.frameLength)), 0.000_01))
        return Double(min(max((db + 50) / 40, 0), 1))
    }
}
