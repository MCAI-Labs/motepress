import AppKit
import UniformTypeIdentifiers

let data: Data
if CommandLine.arguments.last == "paste" {
    let board = NSPasteboard.general
    if let png = board.data(forType: .png) {
        data = png
    } else if let tiff = board.data(forType: .tiff),
              let bitmap = NSBitmapImageRep(data: tiff),
              let png = bitmap.representation(using: .png, properties: [:]) {
        data = png
    } else {
        exit(1)
    }
} else {
    let app = NSApplication.shared
    app.setActivationPolicy(.accessory)
    app.activate(ignoringOtherApps: true)
    let panel = NSOpenPanel()
    panel.allowedContentTypes = [.png, .jpeg, .webP]
    panel.canChooseDirectories = false
    guard panel.runModal() == .OK, let url = panel.url,
          let size = try url.resourceValues(forKeys: [.fileSizeKey]).fileSize,
          size <= 10485760 else { exit(1) }
    data = try Data(contentsOf: url)
}
guard data.count <= 10485760 else { exit(1) }
FileHandle.standardOutput.write(data)
