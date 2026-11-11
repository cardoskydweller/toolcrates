// Renders a synthetic phone-shaped PNG with known text at known places, for the OCR engine test.
import AppKit
let args = CommandLine.arguments
let out = args[1]
let (w, h) = (402.0 * 2, 874.0 * 2)  // an iPhone-class screen in points, at 2x
let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: Int(w), pixelsHigh: Int(h), bitsPerSample: 8,
                           samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB,
                           bytesPerRow: 0, bitsPerPixel: 0)!
NSGraphicsContext.saveGraphicsState()
NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
NSColor.white.setFill(); NSRect(x: 0, y: 0, width: w, height: h).fill()
// (text, top-left y in points, size)
let items: [(String, Double, Double)] = [("example-login.test", 70, 15), ("Welcome back", 300, 28), ("Email address", 591, 17), ("Sign in", 734, 20)]
for (s, top, size) in items {
    let attrs: [NSAttributedString.Key: Any] = [.font: NSFont.systemFont(ofSize: size * 2), .foregroundColor: NSColor.black]
    let a = NSAttributedString(string: s, attributes: attrs)
    let sz = a.size()
    // AppKit's origin is bottom-left; place the text's top at `top` points from the top.
    a.draw(at: NSPoint(x: (w - sz.width) / 2, y: h - top * 2 - sz.height / 2))
}
NSGraphicsContext.restoreGraphicsState()
try! rep.representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: out))
