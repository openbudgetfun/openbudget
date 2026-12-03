import AVFoundation
import LeptosKitBridge
import UIKit
#if canImport(LeptosKitAppShortcuts)
    import LeptosKitAppShortcuts
#endif
#if canImport(LeptosKitBackground)
    import LeptosKitBackground
#endif
#if canImport(LeptosKitNotifications)
    import LeptosKitNotifications
#endif

@main
final class AppDelegate: UIResponder, UIApplicationDelegate {
    func application(
        _: UIApplication,
        willFinishLaunchingWithOptions _: [UIApplication.LaunchOptionsKey: Any]? = nil
    ) -> Bool {
        #if canImport(LeptosKitNotifications)
            // Before launch finishes: a tap that starts the app is delivered as
            // launch ends, and only to a delegate that is already installed. The
            // delegate also lets a notification show while the app is open.
            NotificationsPlugin.installDelegate()
        #endif
        #if canImport(LeptosKitBackground)
            // iOS ends an app that registers a background task's handler after
            // launch finishes, so the handlers go in now; `start` schedules later.
            BackgroundPlugin.registerLaunchHandlers()
        #endif

        return true
    }

    func application(
        _: UIApplication,
        configurationForConnecting session: UISceneSession,
        options _: UIScene.ConnectionOptions
    ) -> UISceneConfiguration {
        let configuration = UISceneConfiguration(name: "Main", sessionRole: session.role)
        configuration.delegateClass = SceneDelegate.self
        return configuration
    }

    func application(
        _: UIApplication,
        performActionFor shortcutItem: UIApplicationShortcutItem,
        completionHandler: @escaping (Bool) -> Void
    ) {
        #if canImport(LeptosKitAppShortcuts)
            AppShortcutsPlugin.noteLaunchIfPresent(id: shortcutItem.type)
        #endif
        completionHandler(true)
    }

    func application(
        _: UIApplication,
        didRegisterForRemoteNotificationsWithDeviceToken deviceToken: Data
    ) {
        #if canImport(LeptosKitNotifications)
            NotificationsPlugin.noteDeviceToken(deviceToken)
        #endif
    }

    func application(
        _: UIApplication,
        didFailToRegisterForRemoteNotificationsWithError error: any Error
    ) {
        #if canImport(LeptosKitNotifications)
            NotificationsPlugin.noteRegistrationFailure(error)
        #endif
    }

    func application(
        _: UIApplication,
        didReceiveRemoteNotification userInfo: [AnyHashable: Any],
        fetchCompletionHandler completionHandler: @escaping (UIBackgroundFetchResult) -> Void
    ) {
        // A push handed to the app without a tap: a silent data message.
        #if canImport(LeptosKitNotifications)
            NotificationsPlugin.noteRemoteNotification(userInfo)
            completionHandler(.newData)
        #else
            completionHandler(.noData)
        #endif
    }
}

final class SceneDelegate: UIResponder, UIWindowSceneDelegate {
    var window: UIWindow?

    func scene(
        _ scene: UIScene,
        willConnectTo _: UISceneSession,
        options: UIScene.ConnectionOptions
    ) {
        guard let scene = scene as? UIWindowScene else { return }

        let window = UIWindow(windowScene: scene)
        installController(in: window)
        self.window = window
        window.makeKeyAndVisible()

        #if canImport(LeptosKitAppShortcuts)

            if let shortcut = options.shortcutItem {
                AppShortcutsPlugin.noteLaunchIfPresent(id: shortcut.type)
            }

        #endif
    }

    func windowScene(
        _: UIWindowScene,
        performActionFor shortcutItem: UIApplicationShortcutItem,
        completionHandler: @escaping (Bool) -> Void
    ) {
        #if canImport(LeptosKitAppShortcuts)
            AppShortcutsPlugin.noteLaunchIfPresent(id: shortcutItem.type)
        #endif
        completionHandler(true)
    }

    private func installController(in window: UIWindow) {
        do {
            window.rootViewController = try applicationController()
        } catch {
            NativeLog.error(NativeLog.bridge, "cannot start the app", error)
            let controller = UIViewController()
            let label = UILabel()
            label.text = error.localizedDescription
            label.numberOfLines = 0
            label.accessibilityIdentifier = "leptoskit-error"
            controller.view = label
            window.rootViewController = controller
        }
    }

    private func applicationController() throws -> LeptosKitApplicationController {
        guard let embedded = Bundle.main.url(forResource: "app", withExtension: "lkb"),
              let configuration = Bundle.main.url(
                  forResource: "codepush", withExtension: "json"
              )
        else {
            throw CocoaError(.fileNoSuchFile)
        }

        return try LeptosKitApplicationController(
            embedded: Data(contentsOf: embedded), configuration: Data(contentsOf: configuration),
            register: { bridge, dispatcher, context in
                try GeneratedPlugins.register(bridge, dispatcher, context)
                try dispatcher.register(SessionInstallPlugin(), on: bridge)
                try dispatcher.register(ReceiptCameraPlugin(context: context), on: bridge)
            }
        )
    }

    func sceneDidDisconnect(_: UIScene) {
        (window?.rootViewController as? LeptosKitApplicationController)?.close()
        window = nil
    }
}

/// Receives the image from the system camera picker. It accepts no file path.
@MainActor
private final class ReceiptCameraPlugin: NSObject, NativePlugin {
    let name = "receipt-camera"
    let methods: [UInt32] = [0]
    private let context: NativePluginContext
    private var closed = false
    private var busy = false
    private var chooser: UIImagePickerController?
    private var selection: CheckedContinuation<Data, Error>?

    init(context: NativePluginContext) {
        self.context = context
    }

    func invoke(method: UInt32, payload: NativeBuffer) async throws -> Data {
        guard method == 0, payload.count == 0 else { throw PluginError.invalidArgument }
        guard !closed else { throw PluginError.cancelled }
        guard !busy else { throw PluginError.busy }
        guard UIImagePickerController.isSourceTypeAvailable(.camera) else { throw PluginError.unavailable }
        busy = true
        defer { busy = false }

        let authorized = switch AVCaptureDevice.authorizationStatus(for: .video) {
        case .authorized: true
        case .notDetermined: await AVCaptureDevice.requestAccess(for: .video)
        default: false
        }
        guard authorized else { throw PluginError.permissionDenied }
        try Task.checkCancellation()
        guard !closed else { throw PluginError.cancelled }
        let owner = try context.requirePresentationOwner()
        guard owner.presentedViewController == nil else { throw PluginError.busy }
        let picker = UIImagePickerController()
        picker.sourceType = .camera
        picker.delegate = self
        chooser = picker

        return try await withTaskCancellationHandler {
            try await withCheckedThrowingContinuation { continuation in
                selection = continuation
                owner.present(picker, animated: true)
                picker.presentationController?.delegate = self
            }
        } onCancel: {
            Task { @MainActor [weak self] in self?.finish(.failure(PluginError.cancelled)) }
        }
    }

    func close() {
        closed = true
        finish(.failure(PluginError.cancelled))
    }

    func imagePickerControllerDidCancel(_: UIImagePickerController) {
        finish(.failure(PluginError.cancelled))
    }

    func presentationControllerDidDismiss(_: UIPresentationController) {
        finish(.failure(PluginError.cancelled))
    }

    func imagePickerController(
        _: UIImagePickerController,
        didFinishPickingMediaWithInfo info: [UIImagePickerController.InfoKey: Any]
    ) {
        guard let image = info[.originalImage] as? UIImage,
              let bytes = image.jpegData(compressionQuality: 0.85)
        else {
            finish(.failure(PluginError.native))
            return
        }
        guard bytes.count <= 4 * 1024 * 1024 else {
            finish(.failure(PluginError.tooLarge))
            return
        }
        finish(.success(bytes))
    }

    private func finish(_ result: Result<Data, Error>) {
        chooser?.dismiss(animated: true)
        chooser = nil
        selection?.resume(with: result)
        selection = nil
    }
}

extension ReceiptCameraPlugin: UIImagePickerControllerDelegate, UINavigationControllerDelegate {}
extension ReceiptCameraPlugin: UIAdaptivePresentationControllerDelegate {}

/// Keeps the installation marker in the app container, independent of Keychain.
@MainActor
private final class SessionInstallPlugin: NativePlugin {
    let name = "session-install"
    let methods: [UInt32] = [0, 1]

    func invoke(method: UInt32, payload: NativeBuffer) async throws -> Data {
        guard payload.count == 0 else { throw PluginError.invalidArgument }
        let support = try FileManager.default.url(
            for: .applicationSupportDirectory, in: .userDomainMask, appropriateFor: nil, create: true
        )
        var directory = support.appendingPathComponent("OpenBudgetSession", isDirectory: true)
        let marker = directory.appendingPathComponent("installed")
        switch method {
        case 0:
            return Data([FileManager.default.fileExists(atPath: marker.path) ? 1 : 0])
        case 1:
            try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
            var properties = URLResourceValues()
            properties.isExcludedFromBackup = true
            try directory.setResourceValues(properties)
            try Data([1]).write(to: marker, options: .atomic)
            return Data()
        default:
            throw PluginError.invalidArgument
        }
    }
}
