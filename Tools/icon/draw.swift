// Draws the app icon's layers:  swiftc Tools/icon/draw.swift -o build/draw-icon && build/draw-icon
// (Apps/MacSNES/Resources/AppIcon.icon/icon.json puts them together.)
import AppKit

let out = URL(fileURLWithPath: "Apps/MacSNES/Resources/AppIcon.icon/Assets")
let size = 1024.0
func layer(_ name: String, _ draw: (CGContext) -> Void) {
    let c = CGContext(data: nil, width: Int(size), height: Int(size), bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
    draw(c)
    try! NSBitmapImageRep(cgImage: c.makeImage()!).representation(using: .png, properties: [:])!.write(to: out.appendingPathComponent(name + ".png"))
}
func colour(_ r: Double, _ g: Double, _ b: Double, _ a: Double = 1) -> CGColor { CGColor(srgbRed: r, green: g, blue: b, alpha: a) }
let middle = CGPoint(x: size / 2, y: size / 2)

func circle(_ c: CGContext, _ p: CGPoint, _ r: Double) { c.addEllipse(in: CGRect(x: p.x - r, y: p.y - r, width: r * 2, height: r * 2)) }
func shade(_ c: CGContext, _ a: CGColor, _ b: CGColor, from: CGPoint, to: CGPoint) {
    c.drawLinearGradient(CGGradient(colorsSpace: CGColorSpace(name: CGColorSpace.sRGB)!, colors: [a, b] as CFArray, locations: [0, 1])!, start: from, end: to, options: [.drawsBeforeStartLocation, .drawsAfterEndLocation])
}

// The right-hand end of the pad: a round, pale plate, with a dip for each pair of buttons.
layer("pad") { c in
    circle(c, middle, 420); c.clip()
    shade(c, colour(0.93, 0.93, 0.95), colour(0.72, 0.72, 0.77), from: CGPoint(x: 300, y: 940), to: CGPoint(x: 720, y: 90))
    for s in [-1.0, 1] {
        c.saveGState()
        c.translateBy(x: middle.x + s * 104, y: middle.y - s * 104); c.rotate(by: .pi / 4)
        c.addPath(CGPath(roundedRect: CGRect(x: -270, y: -118, width: 540, height: 236), cornerWidth: 118, cornerHeight: 118, transform: nil))
        c.setFillColor(colour(0.55, 0.55, 0.62)); c.fillPath()
        c.restoreGState()
    }
}

// And its four buttons.
layer("buttons") { c in
    let all: [(Double, Double, (Double, Double, Double))] = [(1, 0, (0.88, 0.2, 0.27)), (0, -1, (0.98, 0.78, 0.17)), (0, 1, (0.24, 0.42, 0.92)), (-1, 0, (0.16, 0.66, 0.4))]
    for (x, y, k) in all {
        let p = CGPoint(x: middle.x + x * 208, y: middle.y + y * 208), r = 92.0
        c.saveGState()
        circle(c, p, r); c.clip()
        shade(c, colour(min(1, k.0 * 1.15 + 0.08), min(1, k.1 * 1.15 + 0.08), min(1, k.2 * 1.15 + 0.08)), colour(k.0 * 0.72, k.1 * 0.72, k.2 * 0.72), from: CGPoint(x: p.x - 40, y: p.y + r), to: CGPoint(x: p.x + 40, y: p.y - r))
        c.restoreGState()
    }
}
