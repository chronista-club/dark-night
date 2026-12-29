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
        .defaultSize(width: 640, height: 640)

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

    private var lang: AppLanguage { model.language }

    var body: some View {
        VStack(alignment: .leading, spacing: 15) {
            HStack(alignment: .top, spacing: 12) {
                VStack(alignment: .leading, spacing: 4) {
                    Text("DarkNight")
                        .font(.title.bold())
                    Text(
                        lang.text(
                            "Subterranean Spatial Instrument — Dedicated to Sir Michael Caine",
                            "地下空間演奏楽器 — マイケル・ケイン卿に捧ぐ",
                            "Unterirdisches Rauminstrument — Sir Michael Caine gewidmet"
                        )
                    )
                    .font(.caption)
                    .foregroundStyle(.secondary)
                }
                Spacer()
                VStack(alignment: .trailing, spacing: 8) {
                    Text(statusBadgeText)
                        .font(.caption2.monospaced().bold())
                        .padding(.horizontal, 10)
                        .padding(.vertical, 5)
                        .background(model.isRemoteLive ? Color.green.opacity(0.28) : Color.white.opacity(0.12))
                        .clipShape(Capsule())

                    Picker(
                        lang.text("Language", "言語", "Sprache"),
                        selection: Binding(
                            get: { model.language },
                            set: { model.setLanguage($0) }
                        )
                    ) {
                        ForEach(AppLanguage.allCases) { option in
                            Text(option.displayName).tag(option)
                        }
                    }
                    .pickerStyle(.segmented)
                    .labelsHidden()
                    .frame(width: 220)
                }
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
                    Text(
                        model.isImmersiveOpen
                            ? lang.text("Exit The Bunker", "バンカーから出る", "Bunker verlassen")
                            : lang.text(
                                "Enter The Bunker (Full Space)",
                                "バンカーへ入る（フルスペース）",
                                "Bunker betreten (Full Space)"
                            )
                    )
                    .font(.headline)
                }
                .frame(maxWidth: .infinity)
                .padding(.vertical, 9)
            }
            .buttonStyle(.borderedProminent)
            .tint(model.isImmersiveOpen ? .red : .cyan)

            VStack(alignment: .leading, spacing: 8) {
                HStack {
                    Button {
                        model.toggleStoryPlaying()
                    } label: {
                        Label(
                            model.isStoryPlaying
                                ? lang.text("Pause 32s Story", "32s Story 一時停止", "32s Story pausieren")
                                : lang.text("Play 32s Story", "32s Story 再生", "32s Story abspielen"),
                            systemImage: model.isStoryPlaying ? "pause.fill" : "play.fill"
                        )
                    }
                    Button {
                        model.rewindStory()
                    } label: {
                        Label(
                            lang.text("Rewind 0.0s", "先頭 0.0s", "Zurück 0.0s"),
                            systemImage: "backward.end.fill"
                        )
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
                HStack(spacing: 10) {
                    Text(lang.text("Standalone Performance", "単体空間演奏", "Standalone-Spiel"))
                        .font(.subheadline.bold())
                    Spacer()
                    Toggle(
                        lang.text("Demo 124 BPM", "デモ 124 BPM", "Demo 124 BPM"),
                        isOn: Binding(
                            get: { model.isDemoPulseEnabled },
                            set: { model.setDemoPulse($0) }
                        )
                    )
                    .toggleStyle(.button)
                    .font(.caption.weight(.semibold))
                    .tint(model.isDemoPulseEnabled ? .cyan : .secondary)

                    Button {
                        model.triggerFlash()
                    } label: {
                        Label("Flash", systemImage: "bolt.fill")
                            .font(.caption.weight(.semibold))
                    }
                    .buttonStyle(.bordered)

                    Button {
                        model.releaseManualOverrides()
                    } label: {
                        Label(
                            lang.text("Reset", "解除", "Reset"),
                            systemImage: "arrow.counterclockwise"
                        )
                        .font(.caption.weight(.semibold))
                    }
                    .buttonStyle(.bordered)
                }

                HStack(spacing: 18) {
                    VStack(alignment: .leading, spacing: 4) {
                        HStack {
                            Text(lang.text("Ceiling Intensity", "天井輝度", "Decken-Intensität"))
                                .font(.caption.weight(.medium))
                            Spacer()
                            Text("\(Int((model.ceilingIntensity * 100).rounded()))%")
                                .font(.caption2.monospacedDigit())
                                .foregroundStyle(.secondary)
                        }
                        Slider(
                            value: Binding(
                                get: { Double(model.ceilingIntensity) },
                                set: { model.updateCeilingIntensity(Float($0)) }
                            ),
                            in: 0.0...1.0
                        )
                    }

                    VStack(alignment: .leading, spacing: 4) {
                        HStack {
                            Text(lang.text("Accent Mix", "アクセント", "Akzent-Mix"))
                                .font(.caption.weight(.medium))
                            Spacer()
                            Text("\(Int((model.accentMix * 100).rounded()))%")
                                .font(.caption2.monospacedDigit())
                                .foregroundStyle(.secondary)
                        }
                        Slider(
                            value: Binding(
                                get: { Double(model.accentMix) },
                                set: { model.updateAccentMix(Float($0)) }
                            ),
                            in: 0.0...1.0
                        )
                    }
                }
            }

            VStack(alignment: .leading, spacing: 8) {
                Text(
                    lang.text(
                        "Ceiling & Shader Patterns",
                        "天井 & シェーダ Pattern",
                        "Decken- & Shader-Patterns"
                    )
                )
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
                    Text(
                        lang.text(
                            "Micro-OLED Comfort Exposure",
                            "Micro-OLED 快適露出",
                            "Micro-OLED Komfort-Belichtung"
                        )
                    )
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

            VStack(alignment: .leading, spacing: 6) {
                HStack {
                    Toggle(
                        lang.text("Mac Remote Sync (DNVP v2 HMAC)", "Mac リモート同期 (DNVP v2 HMAC)", "Mac-Remote-Sync (DNVP v2 HMAC)"),
                        isOn: Binding(
                            get: { model.isRemoteSyncEnabled },
                            set: { model.setRemoteSyncEnabled($0) }
                        )
                    )
                    .font(.caption.weight(.semibold))
                    Spacer()
                    Button(lang.text("Rotate Key", "鍵を再生成", "Schlüssel neu")) {
                        model.rotateRemoteSyncToken()
                    }
                    .font(.caption2)
                    .buttonStyle(.bordered)
                }
                if model.isRemoteSyncEnabled {
                    Text("Key: \(model.remoteSyncToken) · \(model.localAddressHint)")
                        .font(.caption2.monospaced())
                        .foregroundStyle(.secondary)
                        .textSelection(.enabled)
                }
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

    private var statusBadgeText: String {
        if model.isRemoteLive {
            return "MAC LIVE (\(model.localAddressHint))"
        }
        let prefix = lang.text("STANDALONE", "単体動作", "EINZELBETRIEB")
        return "\(prefix) (\(model.localAddressHint))"
    }
}
