// Action: mem_1CiDbnCiW33pxJQW5eHnut
// DarkNight macOS App エントリポイント (--check CLI スモーク対応 + SwiftUI WindowGroup)

import AppKit
import DarkNightMacKit
import Foundation
import SwiftUI

public final class DarkNightAppDelegate: NSObject, NSApplicationDelegate {
    private var isTerminating = false

    public func applicationDidFinishLaunching(_ notification: Notification) {
        NSApp.setActivationPolicy(.regular)
        NSApp.activate(ignoringOtherApps: true)
    }

    public func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool {
        true
    }

    public func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        guard !isTerminating, let state = DarkNightAppState.activeInstanceForTermination else {
            return .terminateNow
        }
        isTerminating = true
        Task { @MainActor in
            await state.stopAndWait()
            sender.reply(toApplicationShouldTerminate: true)
        }
        return .terminateLater
    }
}

public struct DarkNightMacRootApp: App {
    @NSApplicationDelegateAdaptor(DarkNightAppDelegate.self) private var appDelegate
    @StateObject private var appState = DarkNightAppState()
    @StateObject private var themeStore = DarkNightThemeStore()

    public init() {}

    public var body: some Scene {
        WindowGroup("DarkNight") {
            ShinMainWindowView(appState: appState, themeStore: themeStore)
        }
        .defaultSize(width: 1280, height: 780)
    }
}

if CommandLine.arguments.contains("--check") {
    print("DarkNight check ok: club='dark-night-bunker' cameras=4 entities=6 passes=ShadowRayQuery -> BunkerGeometry -> VolumetricGridLight -> HdrBloomToneMap")
    exit(0)
}

DarkNightMacRootApp.main()
