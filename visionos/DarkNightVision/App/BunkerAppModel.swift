import Combine
import Darwin
import Foundation
import QuartzCore
import Security

final class BunkerAppModel: ObservableObject {
    static let patternLabels: [String] = [
        "01 Breathe",
        "02 Tunnel",
        "03 Ripple",
        "04 Spectrum",
        "05 Ember",
        "06 Scanlines",
        "07 Rain",
        "08 Cathedral"
    ]

    @Published var language: AppLanguage
    @Published var isImmersiveOpen: Bool = false
    @Published var isStoryPlaying: Bool = true
    @Published var storyPositionSec: Float = 0.0
    @Published var storyDurationSec: Float = 32.0
    @Published var activePatternIndex: Int = 4
    @Published var isDemoPulseEnabled: Bool
    @Published var ceilingIntensity: Float = 0.75
    @Published var accentMix: Float = 0.70
    @Published var exposureScale: Float = 0.78
    @Published var isRemoteSyncEnabled: Bool = false
    @Published var remoteSyncToken: String
    @Published var isRemoteLive: Bool = false
    @Published var localAddressHint: String = "UDP :7889"

    private let lock = NSLock()
    private var engine: OpaquePointer?
    private let bootMediaTime: CFTimeInterval
    private var udpSocketFd: Int32 = -1
    private var uiTimer: Timer?

    init() {
        let initialLanguage = AppLanguage.loadPersisted()
        let initialDemo = (UserDefaults.standard.object(forKey: AppLanguage.demoPulseKey) as? Bool) ?? true
        let initialToken = Self.generateRandomHexToken() ?? ""
        self.language = initialLanguage
        self.isDemoPulseEnabled = initialDemo
        self.remoteSyncToken = initialToken
        self.bootMediaTime = CACurrentMediaTime()
        self.engine = night_engine_new(true)
        if let eng = self.engine {
            night_engine_set_exposure_scale(eng, 0.78)
            night_engine_set_demo_enabled(eng, initialDemo)
            if initialToken.count >= 16 {
                _ = Self.applyEngineDnvpSecretLocked(engine: eng, token: initialToken)
            }
            self.storyDurationSec = night_engine_story_duration_sec(eng)
            self.ceilingIntensity = night_engine_effective_knob(eng, 1)
            self.accentMix = night_engine_effective_knob(eng, 3)
        }
        // F-20: Remote UDP sync defaults to OFF on startup; socket binds only when user explicitly enables it.
        self.localAddressHint = Self.detectLocalIPv4().map { "\($0):7889" } ?? "UDP :7889"

        self.uiTimer = Timer.scheduledTimer(withTimeInterval: 0.2, repeats: true) { [weak self] _ in
            self?.refreshPublishedState()
        }
    }

    deinit {
        uiTimer?.invalidate()
        if udpSocketFd >= 0 {
            Darwin.close(udpSocketFd)
            udpSocketFd = -1
        }
        lock.lock()
        if let eng = engine {
            night_engine_free(eng)
            engine = nil
        }
        lock.unlock()
    }

    func elapsedSec() -> Double {
        max(CACurrentMediaTime() - bootMediaTime, 0.0)
    }

    func setLanguage(_ next: AppLanguage) {
        guard language != next else { return }
        language = next
        next.persist()
    }

    func setDemoPulse(_ enabled: Bool) {
        isDemoPulseEnabled = enabled
        UserDefaults.standard.set(enabled, forKey: AppLanguage.demoPulseKey)
        lock.lock()
        if let eng = engine {
            night_engine_set_demo_enabled(eng, enabled)
        }
        lock.unlock()
    }

    func updateCeilingIntensity(_ value: Float) {
        let clamped = min(max(value, 0.0), 1.0)
        ceilingIntensity = clamped
        lock.lock()
        if let eng = engine {
            night_engine_set_knob(eng, 1, clamped)
        }
        lock.unlock()
    }

    func updateAccentMix(_ value: Float) {
        let clamped = min(max(value, 0.0), 1.0)
        accentMix = clamped
        lock.lock()
        if let eng = engine {
            night_engine_set_knob(eng, 3, clamped)
        }
        lock.unlock()
    }

    func triggerFlash() {
        let now = elapsedSec()
        lock.lock()
        if let eng = engine {
            night_engine_trigger_flash(eng, now)
        }
        lock.unlock()
    }

    func releaseManualOverrides() {
        let now = elapsedSec()
        lock.lock()
        if let eng = engine {
            night_engine_release_overrides(eng, now)
        }
        lock.unlock()
        refreshPublishedState()
    }

    func toggleStoryPlaying() {
        let now = elapsedSec()
        lock.lock()
        if let eng = engine {
            let next = !night_engine_is_story_playing(eng)
            night_engine_set_story_playing(eng, next, now)
        }
        lock.unlock()
        refreshPublishedState()
    }

    func rewindStory() {
        let now = elapsedSec()
        lock.lock()
        if let eng = engine {
            night_engine_rewind_story(eng, now)
        }
        lock.unlock()
        refreshPublishedState()
    }

    func selectPattern(_ index: Int) {
        let now = elapsedSec()
        lock.lock()
        if let eng = engine {
            night_engine_set_story_playing(eng, false, now)
            night_engine_select_pattern(eng, Int32(index))
        }
        lock.unlock()
        refreshPublishedState()
    }

    func updateExposure(_ value: Float) {
        exposureScale = value
        lock.lock()
        if let eng = engine {
            night_engine_set_exposure_scale(eng, value)
        }
        lock.unlock()
    }

    func setRemoteSyncEnabled(_ enabled: Bool) {
        guard isRemoteSyncEnabled != enabled else { return }
        if enabled {
            var activeToken = remoteSyncToken.trimmingCharacters(in: .whitespacesAndNewlines)
            if activeToken.count < 16 {
                guard let fresh = Self.generateRandomHexToken() else {
                    isRemoteSyncEnabled = false
                    return
                }
                activeToken = fresh
            }
            if activeToken != remoteSyncToken {
                remoteSyncToken = activeToken
            }
            lock.lock()
            guard let eng = engine,
                  Self.applyEngineDnvpSecretLocked(engine: eng, token: activeToken)
            else {
                isRemoteSyncEnabled = false
                lock.unlock()
                return
            }
            if udpSocketFd < 0 {
                setupUdpSocket(port: 7889)
            }
            isRemoteSyncEnabled = udpSocketFd >= 0
            lock.unlock()
        } else {
            lock.lock()
            if udpSocketFd >= 0 {
                Darwin.close(udpSocketFd)
                udpSocketFd = -1
            }
            isRemoteSyncEnabled = false
            lock.unlock()
        }
        refreshPublishedState()
    }

    func rotateRemoteSyncToken() {
        guard let next = Self.generateRandomHexToken() else { return }
        lock.lock()
        let applied: Bool
        if let eng = engine {
            applied = Self.applyEngineDnvpSecretLocked(engine: eng, token: next)
        } else {
            applied = false
        }
        lock.unlock()
        if applied {
            remoteSyncToken = next
        }
    }

    /// Called once per XR frame on the CompositorServices render thread.
    func stepSimulationFrame(atElapsedSec nowSec: Double) {
        lock.lock()
        defer { lock.unlock() }
        guard let eng = engine else { return }

        drainUdpPacketsLocked(engine: eng, nowSec: nowSec)
        night_engine_advance_frame(eng, nowSec)
    }

    /// Fills the 256-byte `BunkerUniforms` and 2,816-byte `BunkerRigBuffer` for one eye.
    func fillEyeBuffers(
        eye: inout NightEyeViewC,
        uniformsOut: UnsafeMutablePointer<UInt8>,
        rigOut: UnsafeMutablePointer<UInt8>
    ) -> Bool {
        lock.lock()
        defer { lock.unlock() }
        guard let eng = engine else { return false }
        return withUnsafePointer(to: &eye) { eyePtr in
            night_engine_fill_eye_buffers(eng, eyePtr, uniformsOut, rigOut)
        }
    }

    private func refreshPublishedState() {
        let now = elapsedSec()
        lock.lock()
        guard let eng = engine else {
            lock.unlock()
            return
        }
        let playing = night_engine_is_story_playing(eng)
        let pos = night_engine_story_position_sec(eng, now)
        let dur = night_engine_story_duration_sec(eng)
        let pat = Int(night_engine_active_pattern_index(eng))
        let remote = night_engine_is_remote_live(eng, now)
        let demo = night_engine_is_demo_enabled(eng)
        let ceil = night_engine_effective_knob(eng, 1)
        let accent = night_engine_effective_knob(eng, 3)
        lock.unlock()

        if isStoryPlaying != playing { isStoryPlaying = playing }
        storyPositionSec = pos
        storyDurationSec = max(dur, 1.0)
        if pat >= 0 && activePatternIndex != pat { activePatternIndex = pat }
        if isRemoteLive != remote { isRemoteLive = remote }
        if isDemoPulseEnabled != demo { isDemoPulseEnabled = demo }
        if abs(ceilingIntensity - ceil) > 0.005 { ceilingIntensity = ceil }
        if abs(accentMix - accent) > 0.005 { accentMix = accent }
    }

    private func setupUdpSocket(port: UInt16) {
        let fd = Darwin.socket(AF_INET, SOCK_DGRAM, IPPROTO_UDP)
        guard fd >= 0 else { return }

        var yes: Int32 = 1
        _ = setsockopt(fd, SOL_SOCKET, SO_REUSEADDR, &yes, socklen_t(MemoryLayout<Int32>.size))
        let flags = fcntl(fd, F_GETFL, 0)
        _ = fcntl(fd, F_SETFL, flags | O_NONBLOCK)

        var addr = sockaddr_in()
        addr.sin_len = UInt8(MemoryLayout<sockaddr_in>.size)
        addr.sin_family = sa_family_t(AF_INET)
        addr.sin_port = port.bigEndian
        addr.sin_addr = in_addr(s_addr: INADDR_ANY.bigEndian)

        let bindRes = withUnsafePointer(to: &addr) { ptr in
            ptr.withMemoryRebound(to: sockaddr.self, capacity: 1) { saPtr in
                Darwin.bind(fd, saPtr, socklen_t(MemoryLayout<sockaddr_in>.size))
            }
        }
        if bindRes == 0 {
            udpSocketFd = fd
        } else {
            Darwin.close(fd)
        }
    }

    private func drainUdpPacketsLocked(engine: OpaquePointer, nowSec: Double) {
        guard udpSocketFd >= 0 else { return }
        var buf = [UInt8](repeating: 0, count: 128)
        for _ in 0..<64 {
            let n = buf.withUnsafeMutableBytes { raw -> ssize_t in
                guard let base = raw.baseAddress else { return -1 }
                return Darwin.recv(udpSocketFd, base, raw.count, 0)
            }
            if n < 0 {
                break
            }
            if n != 88 {
                continue
            }
            buf.withUnsafeBufferPointer { ptr in
                if let base = ptr.baseAddress {
                    _ = night_engine_ingest_dnvp(engine, base, Int(n), nowSec)
                }
            }
        }
    }

    @discardableResult
    private static func applyEngineDnvpSecretLocked(engine: OpaquePointer, token: String) -> Bool {
        let utf8 = Array(token.utf8)
        return utf8.withUnsafeBufferPointer { ptr in
            night_engine_set_dnvp_secret(engine, ptr.baseAddress, ptr.count)
        }
    }

    private static func generateRandomHexToken() -> String? {
        var bytes = [UInt8](repeating: 0, count: 16)
        let status = SecRandomCopyBytes(kSecRandomDefault, bytes.count, &bytes)
        guard status == errSecSuccess else { return nil }
        return bytes.map { String(format: "%02x", $0) }.joined()
    }

    private static func detectLocalIPv4() -> String? {
        var ifaddr: UnsafeMutablePointer<ifaddrs>?
        guard getifaddrs(&ifaddr) == 0, let first = ifaddr else { return nil }
        defer { freeifaddrs(first) }

        var cursor: UnsafeMutablePointer<ifaddrs>? = first
        while let current = cursor {
            let interface = current.pointee
            if let addr = interface.ifa_addr, addr.pointee.sa_family == UInt8(AF_INET) {
                let name = String(cString: interface.ifa_name)
                if name == "en0" || name == "en1" {
                    var hostname = [CChar](repeating: 0, count: Int(NI_MAXHOST))
                    if getnameinfo(
                        addr,
                        socklen_t(addr.pointee.sa_len),
                        &hostname,
                        socklen_t(hostname.count),
                        nil,
                        0,
                        NI_NUMERICHOST
                    ) == 0 {
                        return String(cString: hostname)
                    }
                }
            }
            cursor = interface.ifa_next
        }
        return nil
    }
}
