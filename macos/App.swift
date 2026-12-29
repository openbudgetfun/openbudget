import AppKit
import LeptosKitBridge
#if canImport(LeptosKitAppShortcuts)
    import LeptosKitAppShortcuts
#endif
#if canImport(LeptosKitNotifications)
    import LeptosKitNotifications
#endif

@main
@MainActor
final class MacApp: NSObject, NSApplicationDelegate, NSWindowDelegate, NSMenuItemValidation {
    private var window: NSWindow?
    private var controller: LeptosKitMacViewController?
    private let commands = CommandsPlugin()
    private var keyMonitor: Any?
    private static let initialWindowSize = NSSize(width: 1280, height: 800)
    private static let minimumWindowSize = NSSize(width: 380, height: 560)

    static func main() {
        let app = NSApplication.shared
        let delegate = MacApp()
        app.setActivationPolicy(.regular)
        app.delegate = delegate
        app.run()
        withExtendedLifetime(delegate) {}
    }

    func applicationWillFinishLaunching(_: Notification) {
        #if canImport(LeptosKitNotifications)
            // Before launch finishes: a click that starts the app is delivered
            // as launch ends, and only to a delegate that is already installed.
            // The delegate also lets a notification show while the app is open.
            NotificationsPlugin.installDelegate()
        #endif
    }

    func applicationDidFinishLaunching(_: Notification) {
        // One window, one budget: the system's tab bar items would offer
        // tabs that can only ever hold this window.
        NSWindow.allowsAutomaticWindowTabbing = false
        let window = NSWindow(
            contentRect: NSRect(origin: .zero, size: Self.initialWindowSize),
            styleMask: [.titled, .closable, .miniaturizable, .resizable],
            backing: .buffered, defer: false
        )
        window.title = Bundle.main.object(forInfoDictionaryKey: "CFBundleName") as? String
            ?? "LeptosKit"
        window.contentMinSize = Self.minimumWindowSize
        window.isReleasedWhenClosed = false
        window.delegate = self
        installController(in: window)
        self.window = window
        if !window.setFrameUsingName("OpenBudgetMainWindow") {
            window.center()
        }
        window.setFrameAutosaveName("OpenBudgetMainWindow")

        window.makeKeyAndOrderFront(nil)
        NSApp.activate()
        installMenu()
        watchKeys()
    }

    private func installController(in window: NSWindow) {
        do {
            guard let url = Bundle.main.url(forResource: "app", withExtension: "wasm") else {
                throw CocoaError(.fileNoSuchFile)
            }

            let commands = commands
            let controller = try LeptosKitMacViewController(
                wasm: Data(contentsOf: url),
                register: { bridge, dispatcher, context in
                    try GeneratedPlugins.register(bridge, dispatcher, context)
                    try dispatcher.register(commands, on: bridge)
                    try dispatcher.register(DeepLinkPlugin(), on: bridge)
                    try dispatcher.register(TerminalPlugin(), on: bridge)
                    try dispatcher.register(ClipboardPlugin(), on: bridge)
                }
            )
            controller.view.frame = window.contentLayoutRect
            self.controller = controller
            window.contentViewController = controller
        } catch {
            NativeLog.error(NativeLog.bridge, "cannot start the app", error)
            let label = NSTextField(wrappingLabelWithString: error.localizedDescription)
            label.setAccessibilityIdentifier("leptoskit-error")
            label.frame = window.contentLayoutRect
            window.contentView = label
        }
    }

    /// The menu bar is the Mac's keyboard surface. The pinned framework
    /// delivers no key to the guest and gives the runner no call into it, so
    /// each app command goes through the `openbudget-commands` plugin, which
    /// the guest asks for the next command. An item is enabled only where the
    /// guest says its command applies (see `validateMenuItem`).
    private func installMenu() {
        let menu = NSMenu()
        func addMenu(_ title: String) -> NSMenu {
            let item = NSMenuItem()
            let submenu = NSMenu(title: title)
            item.submenu = submenu
            menu.addItem(item)
            return submenu
        }
        func command(
            _ menu: NSMenu, _ title: String, _ command: String, _ key: String,
            _ modifiers: NSEvent.ModifierFlags = .command
        ) {
            let item = menu.addItem(withTitle: title, action: #selector(runCommand(_:)), keyEquivalent: key)
            item.keyEquivalentModifierMask = modifiers
            item.representedObject = command
            item.target = self
        }

        let application = addMenu("OpenBudget")
        application.addItem(withTitle: "About OpenBudget", action: #selector(NSApplication.orderFrontStandardAboutPanel(_:)), keyEquivalent: "")
        application.addItem(.separator())
        command(application, "Settings…", "settings", ",")
        application.addItem(.separator())
        application.addItem(withTitle: "Hide OpenBudget", action: #selector(NSApplication.hide(_:)), keyEquivalent: "h")
        application.addItem(withTitle: "Hide Others", action: #selector(NSApplication.hideOtherApplications(_:)), keyEquivalent: "h")
            .keyEquivalentModifierMask = [.option, .command]
        application.addItem(withTitle: "Show All", action: #selector(NSApplication.unhideAllApplications(_:)), keyEquivalent: "")
        application.addItem(.separator())
        application.addItem(withTitle: "Quit OpenBudget", action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q")

        let file = addMenu("File")
        command(file, "New Transaction", "new-transaction", "n")
        command(file, "New Entry", "new-entry", "N")
        file.addItem(.separator())
        file.addItem(withTitle: "Close Window", action: #selector(NSWindow.performClose(_:)), keyEquivalent: "w")

        // Undo and Redo target this delegate directly. Sent as `undo:` up the
        // responder chain they stop at the window, whose own undo manager
        // holds nothing, so they would stay disabled. Typing in a text field
        // is undone first; otherwise the screen's own Undo runs, the one in
        // its notice.
        let edit = addMenu("Edit")
        edit.addItem(withTitle: "Undo", action: #selector(undoChange(_:)), keyEquivalent: "z").target = self
        edit.addItem(withTitle: "Redo", action: #selector(redoChange(_:)), keyEquivalent: "Z").target = self
        edit.addItem(.separator())
        edit.addItem(withTitle: "Cut", action: #selector(NSText.cut(_:)), keyEquivalent: "x")
        edit.addItem(withTitle: "Copy", action: #selector(NSText.copy(_:)), keyEquivalent: "c")
        edit.addItem(withTitle: "Paste", action: #selector(NSText.paste(_:)), keyEquivalent: "v")
        edit.addItem(withTitle: "Select All", action: #selector(NSText.selectAll(_:)), keyEquivalent: "a")

        let view = addMenu("View")
        for (index, (title, section)) in Self.sections.enumerated() {
            command(view, title, "show:\(section)", "\(index + 1)")
        }
        view.addItem(.separator())
        command(view, "Toggle Sidebar", "toggle-sidebar", "s", [.control, .command])
        view.addItem(withTitle: "Enter Full Screen", action: #selector(NSWindow.toggleFullScreen(_:)), keyEquivalent: "f").keyEquivalentModifierMask = [.control, .command]

        let go = addMenu("Go")
        command(go, "Back", "back", "[")
        command(go, "Search…", "search", "k")

        let windows = addMenu("Window")
        windows.addItem(withTitle: "Minimise", action: #selector(NSWindow.performMiniaturize(_:)), keyEquivalent: "m")
        windows.addItem(withTitle: "Zoom", action: #selector(NSWindow.performZoom(_:)), keyEquivalent: "")
        windows.addItem(.separator())
        windows.addItem(withTitle: "Bring All to Front", action: #selector(NSApplication.arrangeInFront(_:)), keyEquivalent: "")
        NSApp.windowsMenu = windows
        NSApp.helpMenu = addMenu("Help")
        NSApp.mainMenu = menu
    }

    /// The View menu's screens, ⌘1 to ⌘7, by the guest's section names.
    private static let sections = [
        ("Plan", "plan"), ("Accounts", "accounts"), ("Reflect", "reflect"),
        ("Recurring", "recurring"), ("Books", "books"), ("Taxes", "taxes"),
        ("Money Guide", "guide"),
    ]

    @objc private func runCommand(_ sender: NSMenuItem) {
        guard let command = sender.representedObject as? String else { return }
        commands.send(command)
    }

    /// The undo manager of the text being edited in the key window, if any.
    private var typingUndo: UndoManager? {
        (NSApp.keyWindow?.firstResponder as? NSText)?.undoManager
    }

    @objc func undoChange(_: Any?) {
        if let typing = typingUndo, typing.canUndo {
            typing.undo()
        } else {
            commands.send("undo")
        }
    }

    @objc func redoChange(_: Any?) {
        if let typing = typingUndo, typing.canRedo {
            typing.redo()
        } else {
            commands.send("redo")
        }
    }

    /// Enables an item only where the guest says its command applies.
    func validateMenuItem(_ item: NSMenuItem) -> Bool {
        switch item.action {
        case #selector(undoChange(_:)): return typingUndo?.canUndo == true || commands.applies("undo")
        case #selector(redoChange(_:)): return typingUndo?.canRedo == true || commands.applies("redo")
        case #selector(runCommand(_:)):
            guard let command = item.representedObject as? String else { return false }
            return commands.applies(Self.requirement(of: command))
        default: return true
        }
    }

    /// The word in the guest's report that a command needs.
    private static func requirement(of command: String) -> String {
        switch command {
        case "back": return "back"
        case "new-entry", "show:books": return "books"
        case "toggle-sidebar": return "sidebar"
        default: return "budget"
        }
    }

    /// Escape, and the app's single-key shortcuts while no text is being
    /// typed, go to the guest: the framework delivers no key to it. Escape
    /// closes the open sheet, then the selection, as it does on the web.
    private func watchKeys() {
        keyMonitor = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { [weak self] event in
            // Local monitors run on the main thread.
            let used = MainActor.assumeIsolated { self?.forward(event) ?? false }
            return used ? nil : event
        }
    }

    /// Sends a watched key to the guest, and says whether it is used up.
    private func forward(_ event: NSEvent) -> Bool {
        guard event.window === window else { return false }
        let modifiers = event.modifierFlags.intersection([.command, .control, .option])
        let typing = event.window?.firstResponder is NSText
        if event.keyCode == Self.escapeKeyCode, modifiers.isEmpty {
            commands.send("close")
            return !typing
        }
        guard modifiers.isEmpty, !typing,
              let key = event.charactersIgnoringModifiers,
              Self.shortcutKeys.contains(key) else { return false }
        let shift = event.modifierFlags.contains(.shift) ? "s" : ""
        commands.send("key:\(shift):\(key)")
        return true
    }

    private static let escapeKeyCode: UInt16 = 53

    /// The app's own single-key shortcuts (interaction.md §8): add spending,
    /// the shortcut sheet, import and recategorise.
    private static let shortcutKeys: Set<String> = ["n", "?", "i", "r"]

    func applicationDockMenu(_: NSApplication) -> NSMenu? {
        #if canImport(LeptosKitAppShortcuts)
            let items = DockShortcutStore.items

            guard !items.isEmpty else { return nil }
            let menu = NSMenu()

            for item in items {
                let entry = NSMenuItem(
                    title: item.title,
                    action: #selector(activateDockShortcut(_:)),
                    keyEquivalent: ""
                )
                entry.representedObject = item.id
                entry.target = self

                if !item.subtitle.isEmpty {
                    entry.toolTip = item.subtitle
                }

                menu.addItem(entry)
            }

            return menu
        #else

            return nil
        #endif
    }

    #if canImport(LeptosKitAppShortcuts)

        @objc private func activateDockShortcut(_ sender: NSMenuItem) {
            guard let id = sender.representedObject as? String else { return }
            AppShortcutsPlugin.noteLaunchIfPresent(id: id)
        }
    #endif

    func application(_: NSApplication, open urls: [URL]) {
        for url in urls {
            DeepLinkPlugin.note(url)
        }
    }

    func application(
        _: NSApplication,
        continue activity: NSUserActivity,
        restorationHandler _: @escaping ([any NSUserActivityRestoring]) -> Void
    ) -> Bool {
        // A Universal Link: only reaches the app once a signed build carries
        // the associated domains entitlement.
        guard activity.activityType == NSUserActivityTypeBrowsingWeb,
              let url = activity.webpageURL
        else { return false }
        DeepLinkPlugin.note(url)
        return true
    }

    func application(
        _: NSApplication,
        didRegisterForRemoteNotificationsWithDeviceToken deviceToken: Data
    ) {
        #if canImport(LeptosKitNotifications)
            NotificationsPlugin.noteDeviceToken(deviceToken)
        #endif
    }

    func application(
        _: NSApplication,
        didFailToRegisterForRemoteNotificationsWithError error: any Error
    ) {
        #if canImport(LeptosKitNotifications)
            NotificationsPlugin.noteRegistrationFailure(error)
        #endif
    }

    func application(
        _: NSApplication,
        didReceiveRemoteNotification userInfo: [String: Any]
    ) {
        // A push handed to the app without a click: a silent data message.
        #if canImport(LeptosKitNotifications)
            NotificationsPlugin.noteRemoteNotification(userInfo)
        #endif
    }

    func windowWillClose(_: Notification) {
        if let keyMonitor {
            NSEvent.removeMonitor(keyMonitor)
        }
        keyMonitor = nil
        controller?.close()
        controller = nil
    }

    func applicationShouldTerminateAfterLastWindowClosed(_: NSApplication) -> Bool {
        true
    }

    func applicationWillTerminate(_: Notification) {
        controller?.close()
    }
}

/// Carries the menu bar's commands to the guest, which asks for the next
/// one (method 0) and reports which apply (method 1). The pinned framework
/// offers no host-to-guest call on the Mac, so the guest's pending request
/// is the channel: it is answered when a command is chosen.
@MainActor
final class CommandsPlugin: NativePlugin {
    let name = "openbudget-commands"
    let methods: [UInt32] = [0, 1]

    private var waiting: CheckedContinuation<Data, any Error>?
    private var queued: [String] = []
    private var available: Set<String> = []

    /// Commands chosen while the guest was busy wait for it, a few at most:
    /// a held key must not replay long after it was let go.
    private static let maxQueued = 4

    func invoke(method: UInt32, payload: NativeBuffer) async throws -> Data {
        switch method {
        case 0:
            guard waiting == nil else { throw PluginError.busy }
            if !queued.isEmpty {
                return Data(queued.removeFirst().utf8)
            }
            return try await withCheckedThrowingContinuation { waiting = $0 }
        case 1:
            let words = try payload.utf8()
            available = Set(words.split(separator: ",").map(String.init))
            NSApp.mainMenu?.update()
            return Data()
        default:
            throw PluginError.unavailable
        }
    }

    func applies(_ word: String) -> Bool {
        available.contains(word)
    }

    func send(_ command: String) {
        if let waiting {
            self.waiting = nil
            waiting.resume(returning: Data(command.utf8))
            return
        }
        queued.append(command)
        if queued.count > Self.maxQueued {
            queued.removeFirst()
        }
    }

    func close() {
        waiting?.resume(throwing: PluginError.cancelled)
        waiting = nil
        queued.removeAll()
        available.removeAll()
    }
}

/// Links the system opens the app with: `openbudget:` links and, once the
/// web domains are associated with a signed build, the app's own https
/// pages. LeptosKit's deep-link plugin has no Apple side, so this answers
/// its wire format: method 0 drains the queue, 1 lists the scheme, and 2
/// answers once a link is queued, so a link that arrives while the app is
/// open is read at once. The guest decides which links open anything.
/// Nothing here logs a link: an invite link carries its token.
@MainActor
final class DeepLinkPlugin: NativePlugin {
    let name = "deep-link"
    let methods: [UInt32] = [0, 1, 2]

    private static var queued: [String] = []
    private static var lost: UInt64 = 0
    private static var waiting: CheckedContinuation<Data, any Error>?

    /// The bounds LeptosKit's own queue keeps.
    private static let maxQueued = 64
    private static let maxBytes = 8192

    /// Queues a link from the system; anything but the app's scheme or an
    /// https page is dropped here, the rest is checked by the guest.
    static func note(_ url: URL) {
        let text = url.absoluteString
        guard let scheme = url.scheme?.lowercased(),
              scheme == "openbudget" || scheme == "https",
              !text.isEmpty, text.utf8.count <= maxBytes
        else { return }
        queued.append(text)
        if queued.count > maxQueued {
            queued.removeFirst()
            lost += 1
        }
        if let waiting {
            self.waiting = nil
            waiting.resume(returning: Data())
        }
    }

    func invoke(method: UInt32, payload: NativeBuffer) async throws -> Data {
        guard payload.count == 0 else { throw PluginError.invalidArgument }
        switch method {
        case 0:
            var reply = Data()
            Self.append(UInt32(truncatingIfNeeded: Self.lost >> 32), to: &reply)
            Self.append(UInt32(truncatingIfNeeded: Self.lost), to: &reply)
            Self.append(UInt32(Self.queued.count), to: &reply)
            for link in Self.queued {
                var activation = Data()
                Self.append(UInt32(1), to: &activation)
                Self.append(Data(link.utf8), to: &activation)
                Self.append(activation, to: &reply)
            }
            Self.queued.removeAll()
            Self.lost = 0
            return reply
        case 1:
            var reply = Data()
            Self.append(UInt32(1), to: &reply)
            Self.append(Data("openbudget".utf8), to: &reply)
            return reply
        case 2:
            if !Self.queued.isEmpty { return Data() }
            // A reloaded guest asks again: the older request is let go.
            Self.waiting?.resume(throwing: PluginError.cancelled)
            return try await withCheckedThrowingContinuation { Self.waiting = $0 }
        default:
            throw PluginError.unavailable
        }
    }

    private static func append(_ value: UInt32, to data: inout Data) {
        withUnsafeBytes(of: value.littleEndian) { data.append(contentsOf: $0) }
    }

    private static func append(_ bytes: Data, to data: inout Data) {
        append(UInt32(bytes.count), to: &data)
        data.append(bytes)
    }
}

/// Tells the guest where the `openbudget` command inside this app is, so it
/// can show the line that makes the command work in any terminal. Answers
/// the person's home folder and the command, one to a line, or nothing when
/// the app has no command, as in the Mac App Store. `crates/terminal-setup`
/// reads it; Windows and Linux answer from `crates/desktop-host`.
@MainActor
final class TerminalPlugin: NativePlugin {
    let name = "openbudget-terminal"
    let methods: [UInt32] = [0]

    func invoke(method: UInt32, payload: NativeBuffer) async throws -> Data {
        guard method == 0 else { throw PluginError.unavailable }
        guard payload.count == 0 else { throw PluginError.invalidArgument }
        // Resolved, so an app that Nix links into Applications is known by
        // its place in the Nix store.
        let command = Bundle.main.bundleURL.resolvingSymlinksInPath()
            .appendingPathComponent("Contents/Helpers/openbudget").path
        guard FileManager.default.isExecutableFile(atPath: command) else { return Data() }
        return Data("\(NSHomeDirectory())\n\(command)".utf8)
    }
}

/// Copies text for the guest, as method 1 of LeptosKit's `clipboard` plugin
/// does. That plugin is chosen for every app at once, phones included, and
/// only the desktop apps copy so far. The guest cannot read the clipboard.
@MainActor
final class ClipboardPlugin: NativePlugin {
    let name = "clipboard"
    let methods: [UInt32] = [1]

    func invoke(method: UInt32, payload: NativeBuffer) async throws -> Data {
        guard method == 1 else { throw PluginError.unavailable }
        let text = try payload.utf8()
        NSPasteboard.general.clearContents()
        guard NSPasteboard.general.setString(text, forType: .string) else {
            throw PluginError.native
        }
        return Data()
    }
}
