// For scripts/macos/pdf-surface-check.sh and scripts/macos/window-controls-check.sh:
// real mouse and keyboard input and window bounds
// on macOS, as real_input.py gives the Linux runs. The terminal (or
// sshd) running it needs Accessibility access to post events.
//
//   real_input bounds PID      the PID's largest window: x y width height
//   real_input move X Y        move the pointer (screen points)
//   real_input click X Y       left click
//   real_input rclick X Y      right click
//   real_input text PID        every text the PID's accessibility tree
//                                   exposes (what VoiceOver could read), with
//                                   each element's role and position
//   real_input press PID TITLE press the PID's element titled TITLE
//                                   (a context menu item, a button)
//   real_input clickt X Y      left click, and print when (Unix ms,
//                                   just before the button goes up)
//   real_input find PID ROLE TITLE
//                                   the centre of the PID's first ROLE
//                                   element whose title is TITLE: x y
//   real_input key CODE [MODS] press a key (a virtual key code), with the
//                                   modifiers MODS held: cmd, shift, alt
//                                   (Option) and ctrl, joined with +
//                                   (cmd+shift); goes to the frontmost
//                                   app, whichever that is on arrival
//   real_input key-to PID CODE [MODS]
//                              the same key, posted to the PID's process
//                                   alone (CGEvent.postToPid), so no other app
//                                   can receive it
//   real_input type TEXT       type TEXT into the frontmost app, one
//                                   character at a time
//   real_input drag X1 Y1 X2 Y2 [VX VY]
//                              press the left button at X1 Y1, drag to
//                                   X2 Y2 in steps (by way of VX VY) and
//                                   release there
//   real_input xbutton X Y back|forward
//                                   the mouse's back or forward button
//                                   (buttons 3 and 4)
//   real_input windows PID     how many windows of the PID are on screen
//   real_input scroll X Y N    wheel N notches at X Y (negative: down)
//   real_input menu PID        the PID's menu bar items, as paths,
//                                   with any disabled ones marked
//   real_input activate PID    make the PID's app the frontmost one
//   real_input quit PID [WHY]  send the PID's app the quit Apple Event, as
//                                   the Dock's Quit does (to that process only);
//                                   with a four-letter WHY (rlgo, rest, shut...),
//                                   its kAEQuitReason, as loginwindow sends
//                                   one when a log out, restart or shut down
//                                   asks every application to quit
//   real_input notify NAME     post the distributed notification NAME to
//                                   every process of this user that observes it
//                                   (com.apple.screenIsLocked locks every
//                                   HoploDex running: e2e/support/systemNotices.ts)
//   real_input logout          log this user out at once, as the Apple menu's
//                                   Log Out does once confirmed: loginwindow's
//                                   kAEReallyLogOut. Needs Automation for
//                                   loginwindow (scripts/tart-vm.sh setup grants
//                                   Terminal it), and asks nothing without it.
//                                   Ends every app of the session: the macOS
//                                   VM's session check only
import AppKit
import ApplicationServices
import CoreGraphics
import Foundation

let args = CommandLine.arguments

/// A four-letter Apple Event code.
func code(_ text: String) -> OSType { text.utf8.reduce(0) { ($0 << 8) | OSType($1) } }

func post(_ type: CGEventType, _ x: Double, _ y: Double, _ button: CGMouseButton = .left) {
    CGEvent(mouseEventSource: nil, mouseType: type, mouseCursorPosition: CGPoint(x: x, y: y),
            mouseButton: button)!.post(tap: .cghidEventTap)
    usleep(80_000)
}

func attribute(_ element: AXUIElement, _ name: String) -> CFTypeRef? {
    var value: CFTypeRef?
    return AXUIElementCopyAttributeValue(element, name as CFString, &value) == .success ? value : nil
}

func position(_ element: AXUIElement) -> String {
    guard let value = attribute(element, kAXPositionAttribute) else { return "" }
    var point = CGPoint.zero
    AXValueGetValue(value as! AXValue, .cgPoint, &point)
    return " @\(Int(point.x)),\(Int(point.y))"
}

/// Every element under `element`, depth first, with the strings it exposes.
func walk(_ element: AXUIElement, _ depth: Int = 0, _ visit: (AXUIElement, String, [String]) -> Void) {
    guard depth < 60 else { return }
    let role = attribute(element, kAXRoleAttribute) as? String ?? "?"
    let strings = [kAXValueAttribute, kAXTitleAttribute, kAXDescriptionAttribute]
        .compactMap { attribute(element, $0) as? String }.filter { !$0.isEmpty }
    visit(element, role, strings)
    for child in attribute(element, kAXChildrenAttribute) as? [AXUIElement] ?? [] {
        walk(child, depth + 1, visit)
    }
}

switch args.count > 1 ? args[1] : "" {
case "bounds":
    let pid = Int32(args[2])!
    let windows = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as! [[String: Any]]
    let mine = windows.filter { ($0[kCGWindowOwnerPID as String] as? Int32) == pid }
        .compactMap { $0[kCGWindowBounds as String] as? [String: Double] }
        .max { ($0["Width"]! * $0["Height"]!) < ($1["Width"]! * $1["Height"]!) }
    if let b = mine { print(Int(b["X"]!), Int(b["Y"]!), Int(b["Width"]!), Int(b["Height"]!)) } else { exit(1) }
case "move":
    post(.mouseMoved, Double(args[2])!, Double(args[3])!)
case "click":
    let (x, y) = (Double(args[2])!, Double(args[3])!)
    post(.mouseMoved, x, y); post(.leftMouseDown, x, y); post(.leftMouseUp, x, y)
case "rclick":
    let (x, y) = (Double(args[2])!, Double(args[3])!)
    post(.mouseMoved, x, y); post(.rightMouseDown, x, y, .right); post(.rightMouseUp, x, y, .right)
case "clickt":
    let (x, y) = (Double(args[2])!, Double(args[3])!)
    post(.mouseMoved, x, y); post(.leftMouseDown, x, y)
    print(Int64(Date().timeIntervalSince1970 * 1000))
    post(.leftMouseUp, x, y)
case "drag":
    let points = args[2...].map { Double($0)! }
    let (x1, y1, x2, y2) = (points[0], points[1], points[2], points[3])
    var legs = [(x1, y1, x2, y2)]
    if points.count == 6 { legs = [(x1, y1, points[4], points[5]), (points[4], points[5], x2, y2)] }
    post(.mouseMoved, x1, y1); post(.leftMouseDown, x1, y1)
    usleep(200_000)
    for (ax, ay, bx, by) in legs {
        for i in 1...30 {
            let t = Double(i) / 30
            let event = CGEvent(mouseEventSource: nil, mouseType: .leftMouseDragged,
                                mouseCursorPosition: CGPoint(x: ax + (bx - ax) * t, y: ay + (by - ay) * t),
                                mouseButton: .left)!
            event.post(tap: .cghidEventTap)
            usleep(30_000)
        }
    }
    // Rest over the target, so it sees the drag before the release.
    usleep(500_000)
    let rest = CGEvent(mouseEventSource: nil, mouseType: .leftMouseDragged,
                       mouseCursorPosition: CGPoint(x: x2 + 1, y: y2 + 1), mouseButton: .left)!
    rest.post(tap: .cghidEventTap)
    usleep(300_000)
    post(.leftMouseUp, x2 + 1, y2 + 1)
    usleep(300_000)
case "xbutton":
    let (x, y) = (Double(args[2])!, Double(args[3])!)
    // Mouse buttons 3 and 4 (a CGMouseButton has no name for them): the events
    // are "other" mouse events with the button number set.
    let number: Int64 = args[4] == "back" ? 3 : 4
    post(.mouseMoved, x, y)
    for type in [CGEventType.otherMouseDown, .otherMouseUp] {
        let event = CGEvent(mouseEventSource: nil, mouseType: type, mouseCursorPosition: CGPoint(x: x, y: y),
                            mouseButton: .center)!
        event.setIntegerValueField(.mouseEventButtonNumber, value: number)
        event.post(tap: .cghidEventTap)
        usleep(80_000)
    }
case "windows":
    let pid = Int32(args[2])!
    let windows = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as! [[String: Any]]
    print(windows.filter { ($0[kCGWindowOwnerPID as String] as? Int32) == pid }.count)
case "find":
    var found = false
    walk(AXUIElementCreateApplication(Int32(args[2])!)) { element, role, _ in
        guard !found, role == args[3], attribute(element, kAXTitleAttribute) as? String == args[4],
              let p = attribute(element, kAXPositionAttribute), let s = attribute(element, kAXSizeAttribute)
        else { return }
        var point = CGPoint.zero, size = CGSize.zero
        AXValueGetValue(p as! AXValue, .cgPoint, &point); AXValueGetValue(s as! AXValue, .cgSize, &size)
        print(Int(point.x + size.width / 2), Int(point.y + size.height / 2))
        found = true
    }
    if !found { exit(1) }
case "type":
    for unit in args[2].utf16 {
        for down in [true, false] {
            let event = CGEvent(keyboardEventSource: nil, virtualKey: 0, keyDown: down)!
            event.flags = []
            event.keyboardSetUnicodeString(stringLength: 1, unicodeString: [unit])
            event.post(tap: .cghidEventTap)
            usleep(30_000)
        }
    }
case "key", "key-to":
    // "key" posts to the session, so the frontmost app gets it, whichever
    // that is when it arrives; "key-to" posts to one process, so no other app
    // can receive it.
    let target: Int32? = args[1] == "key-to" ? Int32(args[2])! : nil
    let rest = Array(args.dropFirst(target == nil ? 2 : 3))
    let code = CGKeyCode(rest[0])!
    var flags: CGEventFlags = []
    for modifier in (rest.count > 1 ? rest[1] : "").split(separator: "+") {
        switch modifier {
        case "cmd": flags.insert(.maskCommand)
        case "shift": flags.insert(.maskShift)
        case "alt": flags.insert(.maskAlternate)
        case "ctrl": flags.insert(.maskControl)
        default: FileHandle.standardError.write("unknown modifier \(modifier)\n".data(using: .utf8)!); exit(2)
        }
    }
    for down in [true, false] {
        let event = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: down)!
        // Always set: an event with the flags unset takes the modifiers of the
        // key event posted before it, so Escape after Command+O reached nothing
        // (Command+Escape belongs to the system).
        event.flags = flags
        if let pid = target { event.postToPid(pid) } else { event.post(tap: .cghidEventTap) }
        usleep(50_000)
    }
case "scroll":
    let (x, y, n) = (Double(args[2])!, Double(args[3])!, Int32(args[4])!)
    post(.mouseMoved, x, y)
    for _ in 0..<abs(n) {
        CGEvent(scrollWheelEvent2Source: nil, units: .line, wheelCount: 1, wheel1: n > 0 ? 3 : -3, wheel2: 0, wheel3: 0)!
            .post(tap: .cghidEventTap)
        usleep(40_000)
    }
case "menu":
    func items(_ element: AXUIElement, _ path: String, _ depth: Int) {
        guard depth < 8 else { return }
        for child in attribute(element, kAXChildrenAttribute) as? [AXUIElement] ?? [] {
            let title = attribute(child, kAXTitleAttribute) as? String ?? ""
            let here = title.isEmpty ? path : (path.isEmpty ? title : "\(path) > \(title)")
            if !title.isEmpty {
                let enabled = attribute(child, kAXEnabledAttribute) as? Bool ?? true
                print(here + (enabled ? "" : " [disabled]"))
            }
            items(child, here, depth + 1)
        }
    }
    let app = AXUIElementCreateApplication(Int32(args[2])!)
    if let bar = attribute(app, kAXMenuBarAttribute) { items(bar as! AXUIElement, "", 0) }
case "text":
    let app = AXUIElementCreateApplication(Int32(args[2])!)
    // Ask for the full tree, as VoiceOver does (web content is built lazily).
    AXUIElementSetAttributeValue(app, "AXEnhancedUserInterface" as CFString, kCFBooleanTrue)
    usleep(500_000)
    walk(app) { element, role, strings in
        if !strings.isEmpty || role == "AXButton" {
            print("\(role)\(position(element)) \(strings.map { String($0.prefix(100)) })")
        }
    }
case "press":
    var pressed = false
    walk(AXUIElementCreateApplication(Int32(args[2])!)) { element, _, strings in
        if !pressed && strings.contains(args[3]) {
            pressed = AXUIElementPerformAction(element, kAXPressAction as CFString) == .success
        }
    }
    print(pressed ? "pressed" : "not found")
case "activate":
    guard let app = NSRunningApplication(processIdentifier: Int32(args[2])!) else { exit(1) }
    app.activate(options: [.activateAllWindows])
    usleep(300_000)
case "quit":
    guard let pid = Int32(args[2]), let app = NSRunningApplication(processIdentifier: pid)
    else { exit(1) }
    if args.count > 3 {
        // The event itself, with the reason loginwindow adds, addressed to
        // this process alone, and sent without waiting for a reply (the app
        // answers it once it has closed).
        let event = NSAppleEventDescriptor(
            eventClass: code("aevt"), eventID: code("quit"),
            targetDescriptor: NSAppleEventDescriptor(processIdentifier: pid),
            returnID: AEReturnID(kAutoGenerateReturnID),
            transactionID: AETransactionID(kAnyTransactionID))
        event.setParam(NSAppleEventDescriptor(enumCode: code(args[3])), forKeyword: code("why?"))
        let status = AESendMessage(event.aeDesc!, nil, AESendMode(kAENoReply), 5 * 60)
        print(status == noErr ? "sent" : "not sent (\(status))")
    } else {
        // NSRunningApplication.terminate() sends the application a quit Apple
        // Event (kAEQuitApplication), which AppKit answers with terminate:,
        // as for the Dock's Quit. It names one process, so nothing else is
        // asked.
        print(app.terminate() ? "sent" : "not sent")
    }
case "notify":
    // Delivered at once, as loginwindow's are, even to an app in the background.
    DistributedNotificationCenter.default().postNotificationName(
        NSNotification.Name(args[2]), object: nil, userInfo: nil, deliverImmediately: true)
    print("posted")
case "logout":
    let loginwindow = NSAppleEventDescriptor(bundleIdentifier: "com.apple.loginwindow")
    // Checked first, without asking: a missing grant would otherwise raise the
    // Automation prompt over the screen, or fail with nothing said.
    let allowed = AEDeterminePermissionToAutomateTarget(loginwindow.aeDesc, typeWildCard, typeWildCard, false)
    guard allowed == noErr else { print("not allowed (\(allowed))"); exit(1) }
    let event = NSAppleEventDescriptor(
        eventClass: code("aevt"), eventID: code("rlgo"), targetDescriptor: loginwindow,
        returnID: AEReturnID(kAutoGenerateReturnID), transactionID: AETransactionID(kAnyTransactionID))
    let status = AESendMessage(event.aeDesc!, nil, AESendMode(kAENoReply), kAEDefaultTimeout)
    print(status == noErr ? "sent" : "not sent (\(status))")
default:
    FileHandle.standardError.write("usage: bounds PID | move X Y | click X Y | rclick X Y | scroll X Y N | text PID | press PID TITLE | clickt X Y | find PID ROLE TITLE | key CODE [MODS] | key-to PID CODE [MODS] | xbutton X Y back|forward | windows PID | menu PID | activate PID | quit PID [WHY] | notify NAME | logout\n".data(using: .utf8)!)
    exit(2)
}
