// Draw the two drive bays directly at each Finder icon resolution.
import AppKit

let folder = URL(fileURLWithPath: CommandLine.arguments[1])
for size in [16, 32, 128, 256, 512] {
    for scale in [1, 2] {
        let pixels = size * scale
        let image = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: pixels, pixelsHigh: pixels,
            bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
            colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
        NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: image)!
        let factor = CGFloat(pixels) / 1024
        NSGraphicsContext.current!.cgContext.scaleBy(x: factor, y: factor)
        let tile = NSBezierPath(roundedRect: NSRect(x: 100, y: 100, width: 824, height: 824),
                                xRadius: 185, yRadius: 185)
        let deep = NSColor(srgbRed: 0.02, green: 0.16, blue: 0.37, alpha: 1)
        let sky = NSColor(srgbRed: 0.06, green: 0.61, blue: 0.84, alpha: 1)
        NSGradient(starting: deep, ending: sky)!.draw(in: tile, angle: 75)
        for y: CGFloat in [318, 542] {
            NSColor.white.setFill()
            NSBezierPath(roundedRect: NSRect(x: 236, y: y, width: 552, height: 164),
                         xRadius: 52, yRadius: 52).fill()
            deep.setFill()
            NSBezierPath(roundedRect: NSRect(x: 300, y: y + 64, width: 210, height: 36),
                         xRadius: 18, yRadius: 18).fill()
            NSColor(srgbRed: 0, green: 0.73, blue: 0.57, alpha: 1).setFill()
            NSBezierPath(ovalIn: NSRect(x: 648, y: y + 46, width: 72, height: 72)).fill()
        }
        let name = "icon_\(size)x\(size)" + (scale == 2 ? "@2x" : "") + ".png"
        try image.representation(using: .png, properties: [:])!.write(to: folder.appendingPathComponent(name))
    }
}
