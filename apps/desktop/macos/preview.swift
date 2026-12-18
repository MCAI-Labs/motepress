import AppKit
import WebKit

// The viewer accepts only the initial, in-memory document. Links stay offline.
final class Viewer: NSObject, WKNavigationDelegate, NSWindowDelegate {
    func windowWillClose(_ notification: Notification) { NSApp.terminate(nil) }
    func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction,
                 decisionHandler: @escaping (WKNavigationActionPolicy) -> Void) {
        decisionHandler(action.request.url?.scheme == "about" && action.navigationType == .other ? .allow : .cancel)
    }
    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        guard CommandLine.arguments.count == 3 else { return }
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) {
            webView.evaluateJavaScript("""
                [document.querySelector('main,article').offsetWidth,
                 document.documentElement.scrollWidth <= innerWidth,
                 Array.from(document.images).every(i => i.complete && i.naturalWidth > 0),
                 document.links.length]
                """) { data, _ in
                print(data ?? "missing")
                webView.takeSnapshot(with: nil) { image, _ in
                    guard let tiff = image?.tiffRepresentation,
                          let png = NSBitmapImageRep(data: tiff)?.representation(using: .png, properties: [:])
                    else { exit(1) }
                    do { try png.write(to: URL(fileURLWithPath: CommandLine.arguments[2]),options: .withoutOverwriting) }
                    catch { exit(1) }
                    NSApp.terminate(nil)
                }
            }
        }
    }
}
let app = NSApplication.shared
app.setActivationPolicy(.regular)
let viewer = Viewer()
let config = WKWebViewConfiguration()
config.websiteDataStore = .nonPersistent()
config.defaultWebpagePreferences.allowsContentJavaScript = false
let frame = NSRect(x: 0, y: 0, width: 600, height: 790)
let web = WKWebView(frame: frame, configuration: config)
web.navigationDelegate = viewer
let window = NSWindow(contentRect: frame, styleMask: [.titled,.closable,.resizable,.miniaturizable], backing: .buffered, defer: false)
window.title = "MotePress · 手机排版预览"
window.delegate = viewer
window.contentView = web
window.center()
window.makeKeyAndOrderFront(nil)
app.activate(ignoringOtherApps: true)
web.loadHTMLString(try String(contentsOfFile: CommandLine.arguments[1], encoding: .utf8), baseURL: nil)
app.run()
