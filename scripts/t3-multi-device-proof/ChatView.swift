import AppKit
import WebKit

final class ChatView: NSObject, NSApplicationDelegate, WKNavigationDelegate {
    private let url: URL
    private var window: NSWindow?

    init(url: URL) { self.url = url }

    func applicationDidFinishLaunching(_ notification: Notification) {
        let configuration = WKWebViewConfiguration()
        configuration.websiteDataStore = .nonPersistent()
        let view = WKWebView(frame: .zero, configuration: configuration)
        view.navigationDelegate = self
        let window = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: 1000, height: 700),
            styleMask: [.titled, .closable, .resizable, .miniaturizable],
            backing: .buffered, defer: false
        )
        window.title = "T3 Code chat proof — Loading"
        window.contentView = view
        window.center()
        window.makeKeyAndOrderFront(nil)
        self.window = window
        NSApp.activate(ignoringOtherApps: true)
        view.load(URLRequest(url: url))
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }

    func webView(_ view: WKWebView, decidePolicyFor action: WKNavigationAction,
                 decisionHandler: @escaping (WKNavigationActionPolicy) -> Void) {
        guard let target = action.targetFrame, target.isMainFrame,
              let next = action.request.url, sameOrigin(next) else {
            decisionHandler(.cancel)
            return
        }
        decisionHandler(.allow)
    }

    func webView(_ view: WKWebView, didFinish navigation: WKNavigation!) {
        let onThread = view.url.map { sameOrigin($0) && $0.path == url.path } ?? false
        window?.title = onThread ? "T3 Code chat proof — Thread route loaded" : "T3 Code chat proof — Check sign-in"
        print("Thread route loaded: \(onThread). Confirm the conversation in the window.")
        fflush(nil)
    }

    func webView(_ view: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) {
        showFailure()
    }

    func webView(_ view: WKWebView, didFail navigation: WKNavigation!, withError error: Error) {
        showFailure()
    }

    private func sameOrigin(_ next: URL) -> Bool {
        next.scheme == url.scheme && next.host == url.host && next.port == url.port
    }

    private func showFailure() {
        window?.title = "T3 Code chat proof — Load failed"
        print("Load failed. Close the window and check the destination address and sign-in.")
        fflush(nil)
    }
}

guard let input = readLine(), let url = URL(string: input),
      ["http", "https"].contains(url.scheme), url.host != nil,
      url.user == nil, url.password == nil, url.fragment?.hasPrefix("token=") == true else {
    fputs("Expected a T3 Code thread URL with a pairing fragment on stdin.\n", stderr)
    exit(1)
}
let app = NSApplication.shared
let delegate = ChatView(url: url)
app.delegate = delegate
app.setActivationPolicy(.regular)
app.run()
