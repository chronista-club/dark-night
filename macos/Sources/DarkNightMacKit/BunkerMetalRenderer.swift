// Action: mem_1CiDbnCiW33pxJQW5eHnut
// Spec: docs/spec/12-shin-main-window-and-stages.md (REQ-WIN-004)
// macOS 生 Metal 2 パス EDR レンダラ (RGBA16Float HDR Scene -> Bloom & EDR ToneMap) + PNG オフスクリーン撮影

import AppKit
import CoreGraphics
import Foundation
import ImageIO
import Metal
import QuartzCore
import SwiftUI
import UniformTypeIdentifiers

@MainActor
public final class BunkerMetalRenderer {
    public let device: MTLDevice
    private let queue: MTLCommandQueue
    private let scenePipeline: MTLRenderPipelineState
    private let postEdrPipeline: MTLRenderPipelineState
    private let postSdrPipeline: MTLRenderPipelineState
    private let linearSampler: MTLSamplerState
    private var hdrTexture: MTLTexture?

    public init?() {
        guard let dev = MTLCreateSystemDefaultDevice(),
              let cmdQueue = dev.makeCommandQueue()
        else { return nil }
        self.device = dev
        self.queue = cmdQueue

        guard let (sceneSrc, postSrc) = Self.loadShaderMSLSource() else {
            return nil
        }

        let sceneLib: MTLLibrary
        let postLib: MTLLibrary
        do {
            sceneLib = try dev.makeLibrary(source: sceneSrc, options: nil)
            postLib = try dev.makeLibrary(source: postSrc, options: nil)
        } catch {
            NSLog("[DarkNight] Metal library compile error: %@", String(describing: error))
            return nil
        }

        guard let vsMain = sceneLib.makeFunction(name: "vsMain"),
              let fsMain = sceneLib.makeFunction(name: "fsMain"),
              let vsPost = postLib.makeFunction(name: "vsPost"),
              let fsPost = postLib.makeFunction(name: "fsPost")
        else { return nil }

        let makePipeline = { (vs: MTLFunction, fs: MTLFunction, fmt: MTLPixelFormat) throws -> MTLRenderPipelineState in
            let desc = MTLRenderPipelineDescriptor()
            desc.vertexFunction = vs
            desc.fragmentFunction = fs
            desc.colorAttachments[0].pixelFormat = fmt
            return try dev.makeRenderPipelineState(descriptor: desc)
        }

        do {
            self.scenePipeline = try makePipeline(vsMain, fsMain, .rgba16Float)
            self.postEdrPipeline = try makePipeline(vsPost, fsPost, .rgba16Float)
            self.postSdrPipeline = try makePipeline(vsPost, fsPost, .rgba8Unorm)
        } catch {
            NSLog("[DarkNight] Metal pipeline error: %@", String(describing: error))
            return nil
        }

        let sampDesc = MTLSamplerDescriptor()
        sampDesc.minFilter = .linear
        sampDesc.magFilter = .linear
        sampDesc.sAddressMode = .clampToEdge
        sampDesc.tAddressMode = .clampToEdge
        guard let samp = dev.makeSamplerState(descriptor: sampDesc) else { return nil }
        self.linearSampler = samp
    }

    private func ensureHdrTexture(width: Int, height: Int) -> MTLTexture? {
        let w = max(width, 1)
        let h = max(height, 1)
        if let existing = hdrTexture, existing.width == w, existing.height == h {
            return existing
        }
        let desc = MTLTextureDescriptor.texture2DDescriptor(
            pixelFormat: .rgba16Float,
            width: w,
            height: h,
            mipmapped: false
        )
        desc.usage = [.renderTarget, .shaderRead]
        desc.storageMode = .private
        let tex = device.makeTexture(descriptor: desc)
        hdrTexture = tex
        return tex
    }

    @discardableResult
    public func renderToLayer(
        _ layer: CAMetalLayer,
        buffers: CameraGpuBuffers,
        bloomIntensity: Float = 0.48
    ) -> Bool {
        let size = layer.drawableSize
        let w = max(Int(size.width), 1)
        let h = max(Int(size.height), 1)
        guard let drawable = layer.nextDrawable(),
              let hdr = ensureHdrTexture(width: w, height: h),
              let cmdBuf = queue.makeCommandBuffer()
        else { return false }

        encodeTwoPass(
            cmdBuf: cmdBuf,
            hdrTex: hdr,
            dstTex: drawable.texture,
            postPipeline: postEdrPipeline,
            width: w,
            height: h,
            buffers: buffers,
            bloomIntensity: bloomIntensity,
            edrOutput: true
        )
        cmdBuf.present(drawable)
        cmdBuf.commit()
        return true
    }

    public func capturePNG(
        to url: URL,
        width: Int = 1920,
        height: Int = 1080,
        buffers: CameraGpuBuffers,
        bloomIntensity: Float = 0.48
    ) throws {
        let w = max(width, 16)
        let h = max(height, 16)
        guard let hdr = ensureHdrTexture(width: w, height: h) else {
            throw NSError(domain: "DarkNightMetal", code: 1, userInfo: [NSLocalizedDescriptionKey: "HDR texture allocation failed"])
        }
        let sdrDesc = MTLTextureDescriptor.texture2DDescriptor(
            pixelFormat: .rgba8Unorm,
            width: w,
            height: h,
            mipmapped: false
        )
        sdrDesc.usage = [.renderTarget, .shaderRead]
        sdrDesc.storageMode = .shared
        guard let sdr = device.makeTexture(descriptor: sdrDesc),
              let cmdBuf = queue.makeCommandBuffer()
        else {
            throw NSError(domain: "DarkNightMetal", code: 2, userInfo: [NSLocalizedDescriptionKey: "SDR texture allocation failed"])
        }

        encodeTwoPass(
            cmdBuf: cmdBuf,
            hdrTex: hdr,
            dstTex: sdr,
            postPipeline: postSdrPipeline,
            width: w,
            height: h,
            buffers: buffers,
            bloomIntensity: bloomIntensity,
            edrOutput: false
        )
        cmdBuf.commit()
        cmdBuf.waitUntilCompleted()

        let bytesPerRow = w * 4
        var pixels = [UInt8](repeating: 0, count: bytesPerRow * h)
        pixels.withUnsafeMutableBytes { rawPtr in
            if let base = rawPtr.baseAddress {
                sdr.getBytes(
                    base,
                    bytesPerRow: bytesPerRow,
                    from: MTLRegionMake2D(0, 0, w, h),
                    mipmapLevel: 0
                )
            }
        }

        let dir = url.deletingLastPathComponent()
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)

        guard let colorSpace = CGColorSpace(name: CGColorSpace.sRGB),
              let provider = CGDataProvider(data: Data(pixels) as CFData),
              let cgImage = CGImage(
                  width: w,
                  height: h,
                  bitsPerComponent: 8,
                  bitsPerPixel: 32,
                  bytesPerRow: bytesPerRow,
                  space: colorSpace,
                  bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.premultipliedLast.rawValue),
                  provider: provider,
                  decode: nil,
                  shouldInterpolate: false,
                  intent: .defaultIntent
              ),
              let dest = CGImageDestinationCreateWithURL(url as CFURL, UTType.png.identifier as CFString, 1, nil)
        else {
            throw NSError(domain: "DarkNightMetal", code: 3, userInfo: [NSLocalizedDescriptionKey: "PNG encoding failed"])
        }
        CGImageDestinationAddImage(dest, cgImage, nil)
        if !CGImageDestinationFinalize(dest) {
            throw NSError(domain: "DarkNightMetal", code: 4, userInfo: [NSLocalizedDescriptionKey: "PNG write failed"])
        }
    }

    private func encodeTwoPass(
        cmdBuf: MTLCommandBuffer,
        hdrTex: MTLTexture,
        dstTex: MTLTexture,
        postPipeline: MTLRenderPipelineState,
        width: Int,
        height: Int,
        buffers: CameraGpuBuffers,
        bloomIntensity: Float,
        edrOutput: Bool
    ) {
        let pass1 = MTLRenderPassDescriptor()
        pass1.colorAttachments[0].texture = hdrTex
        pass1.colorAttachments[0].loadAction = .dontCare
        pass1.colorAttachments[0].storeAction = .store

        if let enc1 = cmdBuf.makeRenderCommandEncoder(descriptor: pass1) {
            enc1.setRenderPipelineState(scenePipeline)
            buffers.uniforms.withUnsafeBytes { uRaw in
                if let base = uRaw.baseAddress {
                    enc1.setVertexBytes(base, length: 256, index: 0)
                    enc1.setFragmentBytes(base, length: 256, index: 0)
                }
            }
            buffers.rig.withUnsafeBytes { rRaw in
                if let base = rRaw.baseAddress {
                    enc1.setVertexBytes(base, length: 2816, index: 1)
                    enc1.setFragmentBytes(base, length: 2816, index: 1)
                }
            }
            enc1.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: 3)
            enc1.endEncoding()
        }

        let pass2 = MTLRenderPassDescriptor()
        pass2.colorAttachments[0].texture = dstTex
        pass2.colorAttachments[0].loadAction = .dontCare
        pass2.colorAttachments[0].storeAction = .store

        let postUniforms: [Float] = [
            1.0 / Float(max(width, 1)),
            1.0 / Float(max(height, 1)),
            min(max(bloomIntensity, 0.0), 4.0),
            edrOutput ? 1.0 : 0.0,
        ]

        if let enc2 = cmdBuf.makeRenderCommandEncoder(descriptor: pass2) {
            enc2.setRenderPipelineState(postPipeline)
            postUniforms.withUnsafeBytes { pRaw in
                if let base = pRaw.baseAddress {
                    enc2.setVertexBytes(base, length: 16, index: 0)
                    enc2.setFragmentBytes(base, length: 16, index: 0)
                }
            }
            enc2.setVertexTexture(hdrTex, index: 0)
            enc2.setFragmentTexture(hdrTex, index: 0)
            enc2.setVertexSamplerState(linearSampler, index: 0)
            enc2.setFragmentSamplerState(linearSampler, index: 0)
            enc2.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: 3)
            enc2.endEncoding()
        }
    }

    private static func loadShaderMSLSource() -> (scene: String, post: String)? {
        // 1. .app バンドル内の事前コンパイル済み MSL (Contents/Resources/shaders/*.msl)
        if let resURL = Bundle.main.resourceURL {
            let sceneURL = resURL.appendingPathComponent("shaders/bunker_scene.msl")
            let postURL = resURL.appendingPathComponent("shaders/hdr_post.msl")
            if let s = try? String(contentsOf: sceneURL, encoding: .utf8),
               let p = try? String(contentsOf: postURL, encoding: .utf8)
            {
                return (s, p)
            }
        }

        // 2. 開発実行時: dist/DarkNight.app/Contents/Resources/shaders/*.msl または slangc コンパイル
        let fm = FileManager.default
        let candidates = [
            URL(fileURLWithPath: fm.currentDirectoryPath),
            URL(fileURLWithPath: CommandLine.arguments.first ?? "").deletingLastPathComponent()
                .appendingPathComponent("../../..").standardized,
        ]
        for root in candidates {
            let distScene = root.appendingPathComponent("dist/DarkNight.app/Contents/Resources/shaders/bunker_scene.msl")
            let distPost = root.appendingPathComponent("dist/DarkNight.app/Contents/Resources/shaders/hdr_post.msl")
            if let s = try? String(contentsOf: distScene, encoding: .utf8),
               let p = try? String(contentsOf: distPost, encoding: .utf8)
            {
                return (s, p)
            }

            let slangScene = root.appendingPathComponent("shaders/bunker_scene.slang")
            let slangPost = root.appendingPathComponent("shaders/hdr_post.slang")
            if fm.fileExists(atPath: slangScene.path), fm.fileExists(atPath: slangPost.path),
               let s = compileSlang(at: slangScene.path),
               let p = compileSlang(at: slangPost.path)
            {
                return (s, p)
            }
        }
        return nil
    }

    private static func compileSlang(at path: String) -> String? {
        let slangBins = [
            ProcessInfo.processInfo.environment["SLANGC"],
            "/opt/homebrew/bin/slangc",
            "/usr/local/bin/slangc",
            "/Applications/kitty.app/Contents/MacOS/slangc",
        ].compactMap { $0 }.filter { FileManager.default.isExecutableFile(atPath: $0) }
        guard let bin = slangBins.first else { return nil }

        let proc = Process()
        proc.executableURL = URL(fileURLWithPath: bin)
        proc.arguments = [path, "-target", "metal"]
        let pipe = Pipe()
        proc.standardOutput = pipe
        proc.standardError = Pipe()
        do {
            try proc.run()
            let data = pipe.fileHandleForReading.readDataToEndOfFile()
            proc.waitUntilExit()
            guard proc.terminationStatus == 0 else { return nil }
            return String(data: data, encoding: .utf8)
        } catch {
            return nil
        }
    }
}

// MARK: - SwiftUI EDR Viewport (Play / Edit フル 60fps + Compose 上部 3D Field オンデマンド 30fps 投影)

public struct BunkerMetalView: NSViewRepresentable {
    @ObservedObject public var appState: DarkNightAppState
    public var interactiveSculpt: Bool
    public var preferredFPS: Double
    public var demandDriven: Bool

    public init(
        appState: DarkNightAppState,
        interactiveSculpt: Bool = true,
        preferredFPS: Double = 60.0,
        demandDriven: Bool = false
    ) {
        self.appState = appState
        self.interactiveSculpt = interactiveSculpt
        self.preferredFPS = preferredFPS
        self.demandDriven = demandDriven
    }

    public func makeNSView(context: Context) -> BunkerMetalNSView {
        let view = BunkerMetalNSView(
            appState: appState,
            interactiveSculpt: interactiveSculpt,
            preferredFPS: preferredFPS,
            demandDriven: demandDriven
        )
        view.startRenderTimer()
        return view
    }

    public func updateNSView(_ nsView: BunkerMetalNSView, context: Context) {
        nsView.interactiveSculpt = interactiveSculpt
        nsView.demandDriven = demandDriven
        nsView.drawIfDirty()
    }

    public static func dismantleNSView(_ nsView: BunkerMetalNSView, coordinator: ()) {
        nsView.stopRenderTimer()
    }
}

@MainActor
public final class BunkerMetalNSView: NSView {
    private weak var appState: DarkNightAppState?
    public var interactiveSculpt: Bool
    public var preferredFPS: Double
    public var demandDriven: Bool
    private let metalLayer = CAMetalLayer()
    private var timer: Timer?
    private var lastRenderedRevision: UInt64 = 0
    private var lastRenderedDrawableSize: CGSize = .zero

    public init(
        appState: DarkNightAppState,
        interactiveSculpt: Bool,
        preferredFPS: Double = 60.0,
        demandDriven: Bool = false
    ) {
        self.appState = appState
        self.interactiveSculpt = interactiveSculpt
        self.preferredFPS = max(preferredFPS, 1.0)
        self.demandDriven = demandDriven
        super.init(frame: .zero)
        wantsLayer = true
        layer = metalLayer
        configureLayer()
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    private func configureLayer() {
        metalLayer.device = appState?.metalRenderer?.device ?? MTLCreateSystemDefaultDevice()
        metalLayer.pixelFormat = .rgba16Float
        metalLayer.wantsExtendedDynamicRangeContent = true
        metalLayer.colorspace = CGColorSpace(name: CGColorSpace.extendedLinearSRGB)
        metalLayer.framebufferOnly = true
        metalLayer.contentsScale = NSScreen.main?.backingScaleFactor ?? 2.0
    }

    public override func layout() {
        super.layout()
        let scale = window?.backingScaleFactor ?? NSScreen.main?.backingScaleFactor ?? 2.0
        metalLayer.contentsScale = scale
        metalLayer.drawableSize = CGSize(
            width: max(bounds.width * scale, 1),
            height: max(bounds.height * scale, 1)
        )
        drawIfDirty()
    }

    public func startRenderTimer() {
        stopRenderTimer()
        let interval = 1.0 / max(preferredFPS, 1.0)
        let t = Timer(timeInterval: interval, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated {
                self?.drawFrame(allowSimulationStep: true)
            }
        }
        RunLoop.main.add(t, forMode: .common)
        timer = t
    }

    public func stopRenderTimer() {
        timer?.invalidate()
        timer = nil
    }

    /// `updateNSView` / `layout()` から呼ばれる同期再描画エントリ。
    /// SwiftUI view update / AppKit layout パス中に `@Published` を書き換えないよう、`stepAndSampleBuffers` は決して呼ばず、
    /// かつ動的アニメーション進行中 (`isComposeMotionActive() == true`) はサイズ変更時を除き 30Hz 単一タイマーにスケジューリングを一元化する。
    public func drawIfDirty() {
        guard demandDriven, let appState else { return }
        let size = metalLayer.drawableSize
        let sizeChanged = lastRenderedDrawableSize != size
        let revChanged = lastRenderedRevision != appState.renderRevision
        if sizeChanged || (!appState.isComposeMotionActive() && revChanged) {
            drawFrame(allowSimulationStep: false)
        }
    }

    private func drawFrame(allowSimulationStep: Bool) {
        guard let appState, let renderer = appState.metalRenderer else { return }
        let size = metalLayer.drawableSize
        guard size.width >= 2, size.height >= 2 else { return }
        let aspect = Float(size.width / max(size.height, 1))

        if demandDriven {
            let motionActive = allowSimulationStep && appState.isComposeMotionActive()
            let dirty = (lastRenderedRevision != appState.renderRevision) || (lastRenderedDrawableSize != size)
            guard motionActive || dirty else { return }

            let buffers = motionActive
                ? appState.stepAndSampleBuffers(aspect: aspect)
                : appState.engine.fillCameraBuffers(aspect: aspect)
            if let buffers, renderer.renderToLayer(metalLayer, buffers: buffers) {
                lastRenderedRevision = appState.renderRevision
                lastRenderedDrawableSize = size
            }
            return
        }

        if let buffers = appState.stepAndSampleBuffers(aspect: aspect),
           renderer.renderToLayer(metalLayer, buffers: buffers)
        {
            lastRenderedRevision = appState.renderRevision
            lastRenderedDrawableSize = size
        }
    }

    // MARK: - Mouse Spatial Sculpting (Play stage)

    public override func mouseDragged(with event: NSEvent) {
        guard interactiveSculpt, let appState else { return }
        let loc = convert(event.locationInWindow, from: nil)
        let w = max(bounds.width, 1)
        let h = max(bounds.height, 1)
        let accent = min(max(Double(loc.x / w), 0.0), 1.0)
        let ceiling = min(max(Double(loc.y / h), 0.0), 1.0) // NSView origin is bottom-left: up = brighter
        appState.setKnob(1, value: ceiling)
        appState.setKnob(3, value: accent)
    }

    public override func rightMouseDown(with event: NSEvent) {
        guard let appState else { return }
        appState.cycleNextCamera()
    }

    public override func scrollWheel(with event: NSEvent) {
        guard interactiveSculpt, let appState else { return }
        let dy = Double(event.scrollingDeltaY) * (event.hasPreciseScrollingDeltas ? 0.004 : 0.03)
        let dx = Double(event.scrollingDeltaX) * (event.hasPreciseScrollingDeltas ? 0.004 : 0.03)
        if abs(dy) > 1e-5 {
            appState.setKnob(2, value: appState.knobValues[1] + dy)
        }
        if abs(dx) > 1e-5 {
            appState.setKnob(5, value: appState.knobValues[4] + dx)
        }
    }
}
