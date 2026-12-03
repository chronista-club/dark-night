import CompositorServices
import SwiftUI

struct BunkerLayerConfiguration: CompositorLayerConfiguration {
    func makeConfiguration(
        capabilities: LayerRenderer.Capabilities,
        configuration: inout LayerRenderer.Configuration
    ) {
        configuration.colorFormat = .rgba16Float
        configuration.depthFormat = .depth32Float
        configuration.layout = .dedicated
        // Keep linear 1:1 viewport-to-texture mapping for our 2-pass raycast + bloom pipeline
        configuration.isFoveationEnabled = false
    }
}

@main
struct DarkNightVisionApp: App {
    @StateObject private var appModel = BunkerAppModel()

    var body: some Scene {
        WindowGroup {
            BunkerControlView(model: appModel)
        }
        .defaultSize(width: 580, height: 500)

        ImmersiveSpace(id: "BunkerSpace") {
            CompositorLayer(configuration: BunkerLayerConfiguration()) { layerRenderer in
                BunkerSpatialRenderer.startRenderLoop(layerRenderer: layerRenderer, model: appModel)
            }
        }
        .immersionStyle(selection: .constant(.full), in: .full)
    }
}

struct BunkerControlView: View {
    @ObservedObject var model: BunkerAppModel
    @State private var didAutoOpen = false
    @Environment(\.openImmersiveSpace) private var openImmersiveSpace
    @Environment(\.dismissImmersiveSpace) private var dismissImmersiveSpace

    private let columns = [
        GridItem(.flexible(), spacing: 10),
        GridItem(.flexible(), spacing: 10),
        GridItem(.flexible(), spacing: 10),
        GridItem(.flexible(), spacing: 10)
    ]

    var body: some View {
        VStack(alignment: .leading, spacing: 18) {
            HStack(alignment: .center) {
                VStack(alignment: .leading, spacing: 4) {
                    Text("DarkNight")
                        .font(.title.bold())
                    Text("Subterranean Spatial Instrument — Dedicated to Sir Michael Caine")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
                Spacer()
                Text(model.isRemoteLive ? "MAC LIVE (\(model.localAddressHint))" : "STANDALONE (\(model.localAddressHint))")
                    .font(.caption2.monospaced().bold())
                    .padding(.horizontal, 10)
                    .padding(.vertical, 6)
                    .background(model.isRemoteLive ? Color.green.opacity(0.28) : Color.white.opacity(0.12))
                    .clipShape(Capsule())
            }

            Button {
                Task {
                    if model.isImmersiveOpen {
                        await dismissImmersiveSpace()
                        model.isImmersiveOpen = false
                    } else {
                        let result = await openImmersiveSpace(id: "BunkerSpace")
                        if case .opened = result {
                            model.isImmersiveOpen = true
                        }
                    }
                }
            } label: {
                HStack {
                    Image(systemName: model.isImmersiveOpen ? "xmark.circle.fill" : "sparkles.tv.fill")
                    Text(model.isImmersiveOpen ? "Exit The Bunker" : "Enter The Bunker (Full Space)")
                        .font(.headline)
                }
                .frame(maxWidth: .infinity)
                .padding(.vertical, 10)
            }
            .buttonStyle(.borderedProminent)
            .tint(model.isImmersiveOpen ? .red : .cyan)

            VStack(alignment: .leading, spacing: 8) {
                HStack {
                    Button {
                        model.toggleStoryPlaying()
                    } label: {
                        Label(
                            model.isStoryPlaying ? "Pause 32s Story" : "Play 32s Story",
                            systemImage: model.isStoryPlaying ? "pause.fill" : "play.fill"
                        )
                    }
                    Button {
                        model.rewindStory()
                    } label: {
                        Label("Rewind 0.0s", systemImage: "backward.end.fill")
                    }
                    Spacer()
                    Text(String(format: "%.1f / %.0fs", model.storyPositionSec, model.storyDurationSec))
                        .font(.caption.monospacedDigit())
                        .foregroundStyle(.secondary)
                }
                ProgressView(
                    value: Double(min(max(model.storyPositionSec, 0), model.storyDurationSec)),
                    total: Double(max(model.storyDurationSec, 1))
                )
            }

            VStack(alignment: .leading, spacing: 8) {
                Text("Luau Ceiling & Shader Patterns")
                    .font(.subheadline.bold())
                LazyVGrid(columns: columns, spacing: 8) {
                    ForEach(0..<BunkerAppModel.patternLabels.count, id: \.self) { idx in
                        Button {
                            model.selectPattern(idx)
                        } label: {
                            Text(BunkerAppModel.patternLabels[idx])
                                .font(.caption.weight(.semibold))
                                .frame(maxWidth: .infinity)
                                .padding(.vertical, 6)
                        }
                        .buttonStyle(.bordered)
                        .tint(model.activePatternIndex == idx ? .cyan : .secondary)
                    }
                }
            }

            VStack(alignment: .leading, spacing: 6) {
                HStack {
                    Text("Micro-OLED Comfort Exposure")
                        .font(.subheadline.bold())
                    Spacer()
                    Text("\(Int((model.exposureScale * 100).rounded()))%")
                        .font(.caption.monospacedDigit())
                        .foregroundStyle(.secondary)
                }
                Slider(
                    value: Binding(
                        get: { Double(model.exposureScale) },
                        set: { model.updateExposure(Float($0)) }
                    ),
                    in: 0.15...1.30
                )
            }
        }
        .padding(24)
        .task {
            guard !didAutoOpen else { return }
            didAutoOpen = true
            let result = await openImmersiveSpace(id: "BunkerSpace")
            if case .opened = result {
                model.isImmersiveOpen = true
            }
        }
    }
}
