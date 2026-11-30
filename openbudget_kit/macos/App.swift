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
final class MacApp: NSObject, NSApplicationDelegate, NSWindowDelegate {
    private var window: NSWindow?
    private var controller: LeptosKitMacViewController?
    private static let initialWindowSize = NSSize(width: 560, height: 760)
    private static let minimumWindowSize = NSSize(width: 240, height: 160)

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
        window.center()

        window.makeKeyAndOrderFront(nil)
        NSApp.activate()
        installMenu()
    }

    private func installController(in window: NSWindow) {
        do {
            guard let url = Bundle.main.url(forResource: "app", withExtension: "wasm") else {
                throw CocoaError(.fileNoSuchFile)
            }

            let controller = try LeptosKitMacViewController(
                wasm: Data(contentsOf: url), register: GeneratedPlugins.register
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

    private func installMenu() {
        let menu = NSMenu()
        let item = NSMenuItem()
        menu.addItem(item)
        let application = NSMenu()
        application.addItem(
            withTitle: "Quit", action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q"
        )
        item.submenu = application
        let editItem = NSMenuItem()
        menu.addItem(editItem)

        let edit = NSMenu(title: "Edit")
        edit.addItem(withTitle: "Undo", action: Selector(("undo:")), keyEquivalent: "z")
        edit.addItem(withTitle: "Redo", action: Selector(("redo:")), keyEquivalent: "Z")
        edit.addItem(.separator())
        edit.addItem(withTitle: "Cut", action: #selector(NSText.cut(_:)), keyEquivalent: "x")
        edit.addItem(withTitle: "Copy", action: #selector(NSText.copy(_:)), keyEquivalent: "c")
        edit.addItem(withTitle: "Paste", action: #selector(NSText.paste(_:)), keyEquivalent: "v")
        edit.addItem(
            withTitle: "Select All", action: #selector(NSText.selectAll(_:)), keyEquivalent: "a"
        )

        editItem.submenu = edit
        NSApp.mainMenu = menu
    }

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
