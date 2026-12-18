import AppKit

// Use the same vector artwork as the Slint window for every Finder icon size.
let source = NSImage(contentsOfFile: CommandLine.arguments[1])!
let bitmap = NSBitmapImageRep(
    bitmapDataPlanes: nil, pixelsWide: 1024, pixelsHigh: 1024,
    bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
    colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0
)!
NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: bitmap)
source.draw(in: NSRect(x: 0, y: 0, width: 1024, height: 1024))
let output = URL(fileURLWithPath: CommandLine.arguments[2])
try bitmap.representation(using: .png, properties: [:])!.write(to: output)
