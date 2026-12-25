// cover.swift <seconds before> <seconds covered>: covers the whole screen with a window of its own for a while. Only for a machine nobody sits at.
import AppKit
let words = CommandLine.arguments.dropFirst().compactMap { Double($0) }
let app = NSApplication.shared
app.setActivationPolicy(.regular)
DispatchQueue.main.asyncAfter(deadline: .now() + words[0]) {
    let window = NSWindow(contentRect: NSScreen.main!.frame, styleMask: .borderless, backing: .buffered, defer: false)
    window.backgroundColor = .black
    window.isOpaque = true
    window.level = .mainMenu + 1
    window.makeKeyAndOrderFront(nil)
    app.activate(ignoringOtherApps: true)
    print("covered"); fflush(stdout)
    DispatchQueue.main.asyncAfter(deadline: .now() + words[1]) {
        window.orderOut(nil)
        print("uncovered"); fflush(stdout)
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) { exit(0) }
    }
}
app.run()
