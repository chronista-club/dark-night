import ARKit
import CompositorServices
import Foundation
import Metal
import simd

final class BunkerSpatialRenderer {
    private static let uniformBufferBytes = 256
    private static let rigBufferBytes = 2816

    private let layerRenderer: LayerRenderer
    private let model: BunkerAppModel
    private let device: MTLDevice
    private let commandQueue: MTLCommandQueue
    private let scenePipeline: MTLRenderPipelineState
    private let depthState: MTLDepthStencilState
    private let postPipeline: MTLRenderPipelineState
    private let linearSampler: MTLSamplerState

    private var eyeHdrTextures: [MTLTexture?] = [nil, nil]
    private var calibratedFloorLift: Float?
    private var uniformScratch = [UInt8](repeating: 0, count: 256)
    private var rigScratch = [UInt8](repeating: 0, count: 2816)

    static func startRenderLoop(layerRenderer: LayerRenderer, model: BunkerAppModel) {
        let thread = Thread {
            guard let renderer = BunkerSpatialRenderer(layerRenderer: layerRenderer, model: model) else {
                return
            }
            renderer.runLoop()
        }
        thread.name = "tech.anycreative.darknight.vision.render"
        thread.qualityOfService = .userInteractive
        thread.start()
    }

    private init?(layerRenderer: LayerRenderer, model: BunkerAppModel) {
        self.layerRenderer = layerRenderer
        self.model = model
        self.device = layerRenderer.device

        guard let queue = device.makeCommandQueue() else {
            print("[DarkNightVision] Failed to create MTLCommandQueue")
            return nil
        }
        self.commandQueue = queue

        let sceneLibrary: MTLLibrary
        let postLibrary: MTLLibrary
        do {
            sceneLibrary = try device.makeLibrary(source: GeneratedShaders.bunkerSceneMSL, options: nil)
            postLibrary = try device.makeLibrary(source: GeneratedShaders.hdrPostMSL, options: nil)
        } catch {
            print("[DarkNightVision] Failed to compile Slang MSL source via Metal.framework: \(error)")
            return nil
        }

        guard let vsMain = sceneLibrary.makeFunction(name: "vsMain"),
              let fsMainStereo = sceneLibrary.makeFunction(name: "fsMainStereo"),
              let vsPost = postLibrary.makeFunction(name: "vsPost"),
              let fsPost = postLibrary.makeFunction(name: "fsPost")
        else {
            print("[DarkNightVision] Missing shader entry points (vsMain/fsMainStereo/vsPost/fsPost)")
            return nil
        }

        let sceneDesc = MTLRenderPipelineDescriptor()
        sceneDesc.label = "BunkerSceneStereoPipeline"
        sceneDesc.vertexFunction = vsMain
        sceneDesc.fragmentFunction = fsMainStereo
        sceneDesc.colorAttachments[0].pixelFormat = .rgba16Float
        sceneDesc.depthAttachmentPixelFormat = .depth32Float

        let postDesc = MTLRenderPipelineDescriptor()
        postDesc.label = "BunkerHdrPostStereoPipeline"
        postDesc.vertexFunction = vsPost
        postDesc.fragmentFunction = fsPost
        postDesc.colorAttachments[0].pixelFormat = layerRenderer.configuration.colorFormat

        do {
            self.scenePipeline = try device.makeRenderPipelineState(descriptor: sceneDesc)
            self.postPipeline = try device.makeRenderPipelineState(descriptor: postDesc)
        } catch {
            print("[DarkNightVision] Failed to build Metal pipeline state: \(error)")
            return nil
        }

        let depthDesc = MTLDepthStencilDescriptor()
        depthDesc.isDepthWriteEnabled = true
        depthDesc.depthCompareFunction = .always
        guard let ds = device.makeDepthStencilState(descriptor: depthDesc) else {
            return nil
        }
        self.depthState = ds

        let sampDesc = MTLSamplerDescriptor()
        sampDesc.minFilter = .linear
        sampDesc.magFilter = .linear
        sampDesc.sAddressMode = .clampToEdge
        sampDesc.tAddressMode = .clampToEdge
        guard let samp = device.makeSamplerState(descriptor: sampDesc) else {
            return nil
        }
        self.linearSampler = samp
    }

    private func ensureEyeHdrTexture(slot: Int, width: Int, height: Int) -> MTLTexture? {
        let safeSlot = min(max(slot, 0), 1)
        if let existing = eyeHdrTextures[safeSlot],
           existing.width == width,
           existing.height == height {
            return existing
        }
        let desc = MTLTextureDescriptor.texture2DDescriptor(
            pixelFormat: .rgba16Float,
            width: max(width, 1),
            height: max(height, 1),
            mipmapped: false
        )
        desc.usage = [.renderTarget, .shaderRead]
        desc.storageMode = .private
        let tex = device.makeTexture(descriptor: desc)
        eyeHdrTextures[safeSlot] = tex
        return tex
    }

    private func runLoop() {
        DispatchQueue.main.async { [weak model = self.model] in
            model?.isImmersiveOpen = true
        }
        defer {
            DispatchQueue.main.async { [weak model = self.model] in
                model?.isImmersiveOpen = false
            }
        }

        let arSession = ARKitSession()
        let worldTracking: WorldTrackingProvider? = WorldTrackingProvider.isSupported
            ? WorldTrackingProvider()
            : nil

        if let wt = worldTracking {
            Task {
                do {
                    try await arSession.run([wt])
                } catch {
                    print("[DarkNightVision] WorldTrackingProvider fallback to standing origin: \(error)")
                }
            }
        }

        while true {
            switch layerRenderer.state {
            case .paused:
                layerRenderer.waitUntilRunning()
                continue
            case .running:
                autoreleasepool {
                    renderNextFrame(worldTracking: worldTracking)
                }
            case .invalidated:
                return
            @unknown default:
                return
            }
        }
    }

    private func renderNextFrame(worldTracking: WorldTrackingProvider?) {
        guard let frame = layerRenderer.queryNextFrame() else { return }

        frame.startUpdate()
        let nowSec = model.elapsedSec()
        model.stepSimulationFrame(atElapsedSec: nowSec)
        frame.endUpdate()

        if let timing = frame.predictTiming() {
            LayerRenderer.Clock().wait(until: timing.optimalInputTime)
        }

        guard let commandBuffer = commandQueue.makeCommandBuffer() else { return }
        guard let drawable = frame.queryDrawable() else {
            frame.startSubmission()
            frame.endSubmission()
            return
        }

        frame.startSubmission()

        let epochDuration = LayerRenderer.Clock.Instant.epoch.duration(
            to: drawable.frameTiming.presentationTime
        )
        let presentationTimestamp = Double(epochDuration.components.seconds)
            + Double(epochDuration.components.attoseconds) * 1e-18

        let deviceAnchor: DeviceAnchor? = {
            guard let wt = worldTracking, wt.state == .running else { return nil }
            return wt.queryDeviceAnchor(atTimestamp: presentationTimestamp)
        }()
        drawable.deviceAnchor = deviceAnchor

        let originFromDevice = deviceAnchor?.originFromAnchorTransform ?? matrix_identity_float4x4
        if calibratedFloorLift == nil {
            if deviceAnchor != nil {
                let rawHeadY = originFromDevice.columns.3.y
                calibratedFloorLift = (rawHeadY < 0.45) ? 1.62 : 0.0
            }
        }
        let liftY = calibratedFloorLift ?? 1.62
        // Stand at z = +4.5m inside the bunker facing the obsidian monolith (z = -4.5m) & horizon slit
        let bunkerStandingOffset = SIMD3<Float>(0.0, liftY, 4.5)

        for viewIndex in 0..<drawable.views.count {
            let view = drawable.views[viewIndex]
            let texIndex = view.textureMap.textureIndex
            guard texIndex < drawable.colorTextures.count,
                  texIndex < drawable.depthTextures.count
            else {
                continue
            }
            let colorTex = drawable.colorTextures[texIndex]
            let depthTex = drawable.depthTextures[texIndex]
            guard let hdrTex = ensureEyeHdrTexture(
                slot: viewIndex,
                width: colorTex.width,
                height: colorTex.height
            ) else {
                continue
            }

            let originFromEye = simd_mul(originFromDevice, view.transform)
            let eyeWorldPos = SIMD3<Float>(
                originFromEye.columns.3.x,
                originFromEye.columns.3.y,
                originFromEye.columns.3.z
            ) + bunkerStandingOffset
            let rightVec = simd_normalize(SIMD3<Float>(
                originFromEye.columns.0.x,
                originFromEye.columns.0.y,
                originFromEye.columns.0.z
            ))
            let upVec = simd_normalize(SIMD3<Float>(
                originFromEye.columns.1.x,
                originFromEye.columns.1.y,
                originFromEye.columns.1.z
            ))
            let forwardVec = simd_normalize(-SIMD3<Float>(
                originFromEye.columns.2.x,
                originFromEye.columns.2.y,
                originFromEye.columns.2.z
            ))

            let proj = drawable.computeProjection(viewIndex: viewIndex)
            let p00 = max(abs(proj.columns.0.x), 1e-4)
            let p11 = max(abs(proj.columns.1.y), 1e-4)
            let tanL = (1.0 - proj.columns.2.x) / p00
            let tanR = (1.0 + proj.columns.2.x) / p00
            let tanT = (1.0 + proj.columns.2.y) / p11
            let tanB = (1.0 - proj.columns.2.y) / p11
            let ndcA = -proj.columns.2.z
            let ndcB = proj.columns.3.z

            var eyeC = NightEyeViewC(
                position: (eyeWorldPos.x, eyeWorldPos.y, eyeWorldPos.z),
                right: (rightVec.x, rightVec.y, rightVec.z),
                up: (upVec.x, upVec.y, upVec.z),
                forward: (forwardVec.x, forwardVec.y, forwardVec.z),
                tangents: (tanL, tanR, tanT, tanB),
                depth_proj: (ndcA, ndcB)
            )

            let filled = uniformScratch.withUnsafeMutableBufferPointer { uPtr in
                rigScratch.withUnsafeMutableBufferPointer { rPtr in
                    guard let uBase = uPtr.baseAddress, let rBase = rPtr.baseAddress else {
                        return false
                    }
                    return model.fillEyeBuffers(eye: &eyeC, uniformsOut: uBase, rigOut: rBase)
                }
            }
            guard filled else { continue }

            let viewport = view.textureMap.viewport

            // Pass 1: Bunker Raycast HDR + Hardware Reverse-Z Depth -> hdrTex + depthTex
            let pass1 = MTLRenderPassDescriptor()
            pass1.colorAttachments[0].texture = hdrTex
            pass1.colorAttachments[0].loadAction = .dontCare
            pass1.colorAttachments[0].storeAction = .store
            pass1.depthAttachment.texture = depthTex
            pass1.depthAttachment.loadAction = .dontCare
            pass1.depthAttachment.storeAction = .store

            if let enc1 = commandBuffer.makeRenderCommandEncoder(descriptor: pass1) {
                enc1.label = "BunkerStereoPass1_Eye\(viewIndex)"
                enc1.setRenderPipelineState(scenePipeline)
                enc1.setDepthStencilState(depthState)
                enc1.setViewport(viewport)
                uniformScratch.withUnsafeBytes { rawU in
                    if let base = rawU.baseAddress {
                        enc1.setVertexBytes(base, length: Self.uniformBufferBytes, index: 0)
                        enc1.setFragmentBytes(base, length: Self.uniformBufferBytes, index: 0)
                    }
                }
                rigScratch.withUnsafeBytes { rawR in
                    if let base = rawR.baseAddress {
                        enc1.setVertexBytes(base, length: Self.rigBufferBytes, index: 1)
                        enc1.setFragmentBytes(base, length: Self.rigBufferBytes, index: 1)
                    }
                }
                enc1.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: 3)
                enc1.endEncoding()
            }

            // Pass 2: HDR Bloom + Linear Extended Dynamic Range -> drawable.colorTextures[viewIndex]
            let pass2 = MTLRenderPassDescriptor()
            pass2.colorAttachments[0].texture = colorTex
            pass2.colorAttachments[0].loadAction = .dontCare
            pass2.colorAttachments[0].storeAction = .store

            var postUniforms = SIMD4<Float>(
                1.0 / Float(max(colorTex.width, 1)),
                1.0 / Float(max(colorTex.height, 1)),
                0.42, // Soft architectural bloom
                1.0   // Linear EDR output for visionOS rgba16Float compositor
            )

            if let enc2 = commandBuffer.makeRenderCommandEncoder(descriptor: pass2) {
                enc2.label = "BunkerStereoPostPass2_Eye\(viewIndex)"
                enc2.setRenderPipelineState(postPipeline)
                enc2.setViewport(viewport)
                withUnsafeBytes(of: &postUniforms) { rawP in
                    if let base = rawP.baseAddress {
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

        drawable.encodePresent(commandBuffer: commandBuffer)
        commandBuffer.commit()
        frame.endSubmission()
    }
}
