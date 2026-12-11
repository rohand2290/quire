// Draws Quire's original icon (a light page with text lines on a dark rounded square)
// and writes assets/Quire.icns. Run from the repo root: swift scripts/make_icon.swift
import AppKit

func render(_ size: Int) -> Data {
    let s = CGFloat(size)
    let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: size, pixelsHigh: size,
                               bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
                               colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
    let inset = s * 0.1
    let bg = NSBezierPath(roundedRect: NSRect(x: inset, y: inset, width: s - 2 * inset, height: s - 2 * inset),
                          xRadius: s * 0.18, yRadius: s * 0.18)
    NSColor(srgbRed: 0x1d / 255.0, green: 0x20 / 255.0, blue: 0x21 / 255.0, alpha: 1).setFill()
    bg.fill()
    let page = NSRect(x: s * 0.3, y: s * 0.22, width: s * 0.4, height: s * 0.56)
    NSColor(srgbRed: 0xeb / 255.0, green: 0xdb / 255.0, blue: 0xb2 / 255.0, alpha: 1).setFill()
    NSBezierPath(roundedRect: page, xRadius: s * 0.02, yRadius: s * 0.02).fill()
    NSColor(srgbRed: 0x45 / 255.0, green: 0x85 / 255.0, blue: 0x88 / 255.0, alpha: 1).setFill()
    for i in 0..<5 {
        let w = i == 4 ? page.width * 0.45 : page.width * 0.7
        NSRect(x: page.minX + page.width * 0.15, y: page.maxY - s * 0.1 - CGFloat(i) * s * 0.075,
               width: w, height: s * 0.03).fill()
    }
    NSGraphicsContext.restoreGraphicsState()
    return rep.representation(using: .png, properties: [:])!
}

let fm = FileManager.default
let set = URL(fileURLWithPath: NSTemporaryDirectory()).appendingPathComponent("Quire.iconset")
try? fm.removeItem(at: set)
try! fm.createDirectory(at: set, withIntermediateDirectories: true)
for base in [16, 32, 128, 256, 512] {
    try! render(base).write(to: set.appendingPathComponent("icon_\(base)x\(base).png"))
    try! render(base * 2).write(to: set.appendingPathComponent("icon_\(base)x\(base)@2x.png"))
}
let p = Process()
p.executableURL = URL(fileURLWithPath: "/usr/bin/iconutil")
p.arguments = ["-c", "icns", set.path, "-o", "assets/Quire.icns"]
try! p.run(); p.waitUntilExit()
exit(p.terminationStatus)
