// Mouse, keyboard and trackpad of a Mac, as commands on standard input.
import Cocoa
setbuf(stdout, nil)
var pos = CGPoint(x: 0, y: 0), flags: CGEventFlags = [], held = "", clicks: Int64 = 1
let src = CGEventSource(stateID: .hidSystemState)
let mods: [Int: CGEventFlags] = [55: .maskCommand, 56: .maskShift, 58: .maskAlternate, 59: .maskControl]
func mouse(_ t: CGEventType, _ b: CGMouseButton) { guard let e = CGEvent(mouseEventSource: src, mouseType: t, mouseCursorPosition: pos, mouseButton: b) else { return }; e.flags = flags; e.setIntegerValueField(.mouseEventClickState, value: clicks); e.post(tap: .cghidEventTap) }
// The largest screen up to 1920 by 1200 this machine offers, for as long as this program runs.
let main = CGMainDisplayID(), modes = (CGDisplayCopyAllDisplayModes(main, nil) as? [CGDisplayMode] ?? []).filter { $0.isUsableForDesktopGUI() }
print("modes " + Set(modes.map { "\($0.width)x\($0.height)" }).sorted().joined(separator: " "))
if let best = modes.filter({ $0.width <= 1920 && $0.height <= 1200 }).max(by: { $0.width * $0.height < $1.width * $1.height }), best.width > CGDisplayPixelsWide(main) { print("set \(best.width)x\(best.height): \(CGDisplaySetDisplayMode(main, best, nil).rawValue)"); usleep(1500000) }
print("trusted \(AXIsProcessTrusted()) screen \(CGDisplayBounds(CGMainDisplayID()))")
while let line = readLine() {
  let w = line.split(separator: " ").map(String.init); guard let c = w.first else { continue }
  func n(_ i: Int) -> Double { i < w.count ? Double(w[i]) ?? 0 : 0 }
  switch c {
  case "move": pos = CGPoint(x: n(1), y: n(2)); mouse(held == "left" ? .leftMouseDragged : held == "right" ? .rightMouseDragged : .mouseMoved, held == "right" ? .right : .left)
  case "down": held = w[1]; clicks = w.count > 2 ? Int64(n(2)) : 1; mouse(held == "left" ? .leftMouseDown : .rightMouseDown, held == "left" ? .left : .right)
  case "up": let h = held; held = ""; mouse(h == "left" ? .leftMouseUp : .rightMouseUp, h == "left" ? .left : .right)
  case "key": let k = Int(n(1)), on = w[2] == "down"; if let m = mods[k] { if on { flags.insert(m) } else { flags.remove(m) } }; if let e = CGEvent(keyboardEventSource: src, virtualKey: CGKeyCode(k), keyDown: on) { e.flags = flags; e.post(tap: .cghidEventTap) }
  case "wheel": if let e = CGEvent(scrollWheelEvent2Source: src, units: .line, wheelCount: 1, wheel1: Int32(n(1)), wheel2: 0, wheel3: 0) { e.location = pos; e.flags = flags; e.post(tap: .cghidEventTap) }
  case "pad": // pad <dy> <dx> <phase 1 began, 2 changed, 4 ended>
    if let e = CGEvent(scrollWheelEvent2Source: src, units: .pixel, wheelCount: 2, wheel1: Int32(n(1)), wheel2: Int32(n(2)), wheel3: 0) { e.location = pos; e.setIntegerValueField(.scrollWheelEventIsContinuous, value: 1); e.setIntegerValueField(.scrollWheelEventScrollPhase, value: Int64(n(3))); e.post(tap: .cghidEventTap) }
  case "pinch": // pinch <change> <phase>, as a trackpad's own gesture
    if let e = CGEvent(source: src) { e.type = CGEventType(rawValue: 29)!; e.location = pos; e.setIntegerValueField(CGEventField(rawValue: 110)!, value: 8); e.setIntegerValueField(CGEventField(rawValue: 132)!, value: Int64(n(2))); e.setDoubleValueField(CGEventField(rawValue: 113)!, value: n(1)); e.post(tap: .cghidEventTap) }
  default: break
  }
  print("ok")
}
