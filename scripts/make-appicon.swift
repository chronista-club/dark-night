#!/usr/bin/env swift
//
// DarkNight AppIcon 生成スクリプト（macOS .iconset & visionOS 3層 AppIcon.solidimagestack）
// Action: mem_1ChjKXzbsZ1NnAaL8aZgZd
//
// 意匠: 地下バンカーの黒曜石コンクリート空間・天井に広がる発光グリッド・奥の地平線アンバースリット・中央モノリス。
// 使い方:
//   swift scripts/make-appicon.swift macos <out.iconset>
//   swift scripts/make-appicon.swift visionos <out/Assets.xcassets>
//   swift scripts/make-appicon.swift repo-icon <out.png>

import AppKit
import CoreGraphics
import Foundation
import ImageIO
import UniformTypeIdentifiers

func fail(_ msg: String) -> Never {
    FileHandle.standardError.write(Data((msg + "\n").utf8))
    exit(2)
}

let srgb = CGColorSpace(name: CGColorSpace.sRGB)!

func color(_ r: CGFloat, _ g: CGFloat, _ b: CGFloat, _ a: CGFloat = 1.0) -> CGColor {
    CGColor(srgbRed: r, green: g, blue: b, alpha: a)
}

func writePNG(_ image: CGImage, to url: URL) throws {
    guard let dest = CGImageDestinationCreateWithURL(
        url as CFURL,
        UTType.png.identifier as CFString,
        1,
        nil
    ) else {
        throw NSError(domain: "DarkNightIcon", code: 1, userInfo: [NSLocalizedDescriptionKey: "CGImageDestination failed"])
    }
    CGImageDestinationAddImage(dest, image, nil)
    if !CGImageDestinationFinalize(dest) {
        throw NSError(domain: "DarkNightIcon", code: 2, userInfo: [NSLocalizedDescriptionKey: "PNG finalize failed"])
    }
}

func drawHorizonAndFloor(in ctx: CGContext, rect: CGRect) {
    let horizonY = rect.minY + rect.height * 0.34

    // Subtle concrete floor reflection glow
    let floorGrad = CGGradient(
        colorsSpace: srgb,
        colors: [
            color(0.08, 0.13, 0.22, 0.55),
            color(0.02, 0.03, 0.05, 0.95)
        ] as CFArray,
        locations: [0.0, 1.0]
    )!
    ctx.saveGState()
    ctx.clip(to: CGRect(x: rect.minX, y: rect.minY, width: rect.width, height: horizonY - rect.minY))
    ctx.drawLinearGradient(
        floorGrad,
        start: CGPoint(x: rect.midX, y: horizonY),
        end: CGPoint(x: rect.midX, y: rect.minY),
        options: []
    )
    ctx.restoreGState()

    // Horizon warm amber slit (#FFB259)
    let slitWidth = rect.width * 0.72
    let slitHeight = max(2.0, rect.height * 0.016)
    let slitRect = CGRect(
        x: rect.midX - slitWidth * 0.5,
        y: horizonY - slitHeight * 0.5,
        width: slitWidth,
        height: slitHeight
    )

    ctx.saveGState()
    ctx.setShadow(
        offset: .zero,
        blur: rect.width * 0.045,
        color: color(1.0, 0.62, 0.22, 0.85)
    )
    ctx.setFillColor(color(1.0, 0.74, 0.38, 0.95))
    ctx.fill(slitRect)
    ctx.restoreGState()
}

func drawCeilingGrid(in ctx: CGContext, rect: CGRect) {
    let rows = 4
    let cols = 5
    let topY = rect.minY + rect.height * 0.90
    let bottomY = rect.minY + rect.height * 0.50

    for r in 0..<rows {
        let t0 = CGFloat(r) / CGFloat(rows)
        let t1 = CGFloat(r + 1) / CGFloat(rows)
        // Perspective foreshortening toward horizon
        let yTop = topY - pow(t0, 1.28) * (topY - bottomY)
        let yBot = topY - pow(t1, 1.28) * (topY - bottomY)
        let rowH = max(1.5, (yTop - yBot) * 0.74)

        let widthTop = rect.width * (0.86 - 0.34 * t0)
        let widthBot = rect.width * (0.86 - 0.34 * t1)
        let rowW = 0.5 * (widthTop + widthBot)
        let startX = rect.midX - rowW * 0.5
        let gapRatio: CGFloat = 0.18
        let cellW = rowW / (CGFloat(cols) + gapRatio * CGFloat(cols - 1))
        let stepX = cellW * (1.0 + gapRatio)

        for c in 0..<cols {
            let cellRect = CGRect(
                x: startX + CGFloat(c) * stepX,
                y: yTop - rowH,
                width: cellW,
                height: rowH
            )
            let radius = min(cellW, rowH) * 0.18
            let path = CGPath(roundedRect: cellRect, cornerWidth: radius, cornerHeight: radius, transform: nil)

            let isCenterColumn = (c == cols / 2)
            let isAccent = (r == 1 && (c == 1 || c == 3))
            let panelColor: CGColor = if isCenterColumn {
                color(0.92, 0.96, 1.00, 0.96 - 0.12 * t0) // Cool White 6500K
            } else if isAccent {
                color(0.32, 0.72, 1.00, 0.88)             // Ice Cyan accent
            } else {
                color(0.76, 0.86, 0.98, 0.68 - 0.14 * t0)
            }

            ctx.saveGState()
            if isCenterColumn || isAccent {
                ctx.setShadow(
                    offset: .zero,
                    blur: rect.width * 0.022,
                    color: color(0.55, 0.80, 1.0, 0.65)
                )
            }
            ctx.addPath(path)
            ctx.setFillColor(panelColor)
            ctx.fillPath()
            ctx.restoreGState()
        }
    }
}

func drawMonolith(in ctx: CGContext, rect: CGRect) {
    let monoW = rect.width * 0.15
    let monoH = rect.height * 0.34
    let monoY = rect.minY + rect.height * 0.17
    let monoRect = CGRect(
        x: rect.midX - monoW * 0.5,
        y: monoY,
        width: monoW,
        height: monoH
    )
    let corner = monoW * 0.08
    let path = CGPath(roundedRect: monoRect, cornerWidth: corner, cornerHeight: corner, transform: nil)

    ctx.saveGState()
    ctx.setShadow(
        offset: CGSize(width: 0, height: -rect.height * 0.015),
        blur: rect.width * 0.03,
        color: color(0.0, 0.0, 0.0, 0.90)
    )
    ctx.addPath(path)
    ctx.setFillColor(color(0.03, 0.04, 0.06, 1.0))
    ctx.fillPath()
    ctx.restoreGState()

    // Crisp rim silhouette lit from ceiling & amber slit
    ctx.addPath(path)
    ctx.setStrokeColor(color(0.78, 0.88, 1.0, 0.72))
    ctx.setLineWidth(max(1.2, rect.width * 0.006))
    ctx.strokePath()
}

func renderIconPlate(size: Int, plateScale: CGFloat) -> CGImage {
    let fSize = CGFloat(size)
    guard let ctx = CGContext(
        data: nil,
        width: size,
        height: size,
        bitsPerComponent: 8,
        bytesPerRow: 0,
        space: srgb,
        bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
    ) else {
        fail("failed to create macOS CGContext")
    }
    ctx.setAllowsAntialiasing(true)
    ctx.interpolationQuality = .high

    let plate = fSize * plateScale
    let origin = (fSize - plate) * 0.5
    let rect = CGRect(x: origin, y: origin, width: plate, height: plate)
    let radius = plate * 0.2246
    let squircle = CGPath(roundedRect: rect, cornerWidth: radius, cornerHeight: radius, transform: nil)

    ctx.saveGState()
    ctx.addPath(squircle)
    ctx.clip()

    // Deep obsidian bunker backdrop
    let bgGrad = CGGradient(
        colorsSpace: srgb,
        colors: [
            color(0.02, 0.03, 0.06, 1.0),
            color(0.05, 0.07, 0.12, 1.0)
        ] as CFArray,
        locations: [0.0, 1.0]
    )!
    ctx.drawLinearGradient(
        bgGrad,
        start: CGPoint(x: rect.midX, y: rect.maxY),
        end: CGPoint(x: rect.midX, y: rect.minY),
        options: []
    )

    drawHorizonAndFloor(in: ctx, rect: rect)
    drawCeilingGrid(in: ctx, rect: rect)
    drawMonolith(in: ctx, rect: rect)
    ctx.restoreGState()

    ctx.addPath(squircle)
    ctx.setStrokeColor(color(0.55, 0.75, 0.98, 0.26))
    ctx.setLineWidth(max(1.0, fSize * 0.006))
    ctx.strokePath()

    guard let img = ctx.makeImage() else { fail("makeImage failed") }
    return img
}

func renderMacIcon(size: Int) -> CGImage {
    renderIconPlate(size: size, plateScale: 0.82)
}

func generateRepoIconPNG(at fileURL: URL, size: Int = 512) throws {
    let parent = fileURL.deletingLastPathComponent()
    try FileManager.default.createDirectory(at: parent, withIntermediateDirectories: true)
    try writePNG(renderIconPlate(size: size, plateScale: 1.0), to: fileURL)
}

func generateMacIconset(at dir: URL) throws {
    try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
    let specs: [(String, Int)] = [
        ("icon_16x16.png", 16),
        ("icon_16x16@2x.png", 32),
        ("icon_32x32.png", 32),
        ("icon_32x32@2x.png", 64),
        ("icon_128x128.png", 128),
        ("icon_128x128@2x.png", 256),
        ("icon_256x256.png", 256),
        ("icon_256x256@2x.png", 512),
        ("icon_512x512.png", 512),
        ("icon_512x512@2x.png", 1024),
    ]
    for (name, px) in specs {
        try writePNG(renderMacIcon(size: px), to: dir.appendingPathComponent(name))
    }
}

func generateVisionSolidImageStack(at xcassetsDir: URL) throws {
    let fm = FileManager.default
    try fm.createDirectory(at: xcassetsDir, withIntermediateDirectories: true)
    let rootContents = """
    {
      "info" : {
        "author" : "xcode",
        "version" : 1
      }
    }
    """
    try rootContents.write(to: xcassetsDir.appendingPathComponent("Contents.json"), atomically: true, encoding: .utf8)

    let stackDir = xcassetsDir.appendingPathComponent("AppIcon.solidimagestack")
    try fm.createDirectory(at: stackDir, withIntermediateDirectories: true)
    let stackContents = """
    {
      "info" : {
        "author" : "xcode",
        "version" : 1
      },
      "layers" : [
        { "filename" : "Front.solidimagestacklayer" },
        { "filename" : "Middle.solidimagestacklayer" },
        { "filename" : "Back.solidimagestacklayer" }
      ]
    }
    """
    try stackContents.write(to: stackDir.appendingPathComponent("Contents.json"), atomically: true, encoding: .utf8)

    let size = 1024
    let canvas = CGRect(x: 0, y: 0, width: size, height: size)

    // 1. Back layer MUST be fully opaque (no alpha channel) for App Store Connect validation
    guard let backCtx = CGContext(
        data: nil,
        width: size,
        height: size,
        bitsPerComponent: 8,
        bytesPerRow: 0,
        space: srgb,
        bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue
    ) else { fail("backCtx failed") }
    backCtx.setAllowsAntialiasing(true)
    let bgGrad = CGGradient(
        colorsSpace: srgb,
        colors: [
            color(0.02, 0.03, 0.06, 1.0),
            color(0.05, 0.08, 0.14, 1.0)
        ] as CFArray,
        locations: [0.0, 1.0]
    )!
    backCtx.drawLinearGradient(
        bgGrad,
        start: CGPoint(x: 512, y: 1024),
        end: CGPoint(x: 512, y: 0),
        options: []
    )
    drawHorizonAndFloor(in: backCtx, rect: canvas.insetBy(dx: 96, dy: 96))
    guard let backImg = backCtx.makeImage() else { fail("backImg failed") }

    // 2. Middle layer (transparent): luminous perspective ceiling grid
    guard let midCtx = CGContext(
        data: nil,
        width: size,
        height: size,
        bitsPerComponent: 8,
        bytesPerRow: 0,
        space: srgb,
        bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
    ) else { fail("midCtx failed") }
    midCtx.setAllowsAntialiasing(true)
    drawCeilingGrid(in: midCtx, rect: canvas.insetBy(dx: 96, dy: 96))
    guard let midImg = midCtx.makeImage() else { fail("midImg failed") }

    // 3. Front layer (transparent): foreground Obsidian Monolith silhouette
    guard let frontCtx = CGContext(
        data: nil,
        width: size,
        height: size,
        bitsPerComponent: 8,
        bytesPerRow: 0,
        space: srgb,
        bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
    ) else { fail("frontCtx failed") }
    frontCtx.setAllowsAntialiasing(true)
    drawMonolith(in: frontCtx, rect: canvas.insetBy(dx: 96, dy: 96))
    guard let frontImg = frontCtx.makeImage() else { fail("frontImg failed") }

    let layers: [(String, CGImage)] = [
        ("Back", backImg),
        ("Middle", midImg),
        ("Front", frontImg),
    ]
    for (name, img) in layers {
        let layerDir = stackDir.appendingPathComponent("\(name).solidimagestacklayer")
        let imgsetDir = layerDir.appendingPathComponent("Content.imageset")
        try fm.createDirectory(at: imgsetDir, withIntermediateDirectories: true)
        try rootContents.write(to: layerDir.appendingPathComponent("Contents.json"), atomically: true, encoding: .utf8)
        let imgContents = """
        {
          "images" : [
            {
              "filename" : "layer.png",
              "idiom" : "vision",
              "scale" : "2x"
            }
          ],
          "info" : {
            "author" : "xcode",
            "version" : 1
          }
        }
        """
        try imgContents.write(to: imgsetDir.appendingPathComponent("Contents.json"), atomically: true, encoding: .utf8)
        try writePNG(img, to: imgsetDir.appendingPathComponent("layer.png"))
    }
}

let args = CommandLine.arguments
guard args.count >= 3 else {
    fail("usage: make-appicon.swift <macos|visionos|repo-icon> <output-path>")
}
let mode = args[1]
let outURL = URL(fileURLWithPath: args[2])

do {
    switch mode {
    case "macos":
        try generateMacIconset(at: outURL)
    case "visionos":
        try generateVisionSolidImageStack(at: outURL)
    case "repo-icon":
        try generateRepoIconPNG(at: outURL)
    default:
        fail("unknown mode '\(mode)' (expected 'macos', 'visionos', or 'repo-icon')")
    }
} catch {
    fail("icon generation failed: \(error)")
}
