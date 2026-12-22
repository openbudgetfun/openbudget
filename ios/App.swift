import AVFoundation
import CoreImage
import CoreImage.CIFilterBuiltins
import Darwin
import ImageIO
import LeptosKitBridge
import UIKit
import UniformTypeIdentifiers
import Vision
import VisionKit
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
    private var splash: SplashController?

    func scene(
        _ scene: UIScene,
        willConnectTo _: UISceneSession,
        options: UIScene.ConnectionOptions
    ) {
        guard let scene = scene as? UIWindowScene else { return }

        let window = UIWindow(windowScene: scene)
        self.window = window
        window.rootViewController = UIViewController()
        window.makeKeyAndVisible()
        splash = SplashController(over: window, in: scene) { [weak self] in
            guard let self, let window = self.window else { return }
            installController(in: window)
        }

        for context in options.urlContexts {
            DeepLinkPlugin.note(context.url)
        }
        for activity in options.userActivities {
            noteWebPage(activity)
        }

        #if canImport(LeptosKitAppShortcuts)

            if let shortcut = options.shortcutItem {
                AppShortcutsPlugin.noteLaunchIfPresent(id: shortcut.type)
            }

        #endif
    }

    func scene(_: UIScene, openURLContexts contexts: Set<UIOpenURLContext>) {
        for context in contexts {
            DeepLinkPlugin.note(context.url)
        }
    }

    func scene(_: UIScene, continue activity: NSUserActivity) {
        noteWebPage(activity)
    }

    /// A Universal Link: only reaches the app once a signed build carries
    /// the associated domains entitlement.
    private func noteWebPage(_ activity: NSUserActivity) {
        guard activity.activityType == NSUserActivityTypeBrowsingWeb,
              let url = activity.webpageURL
        else { return }
        DeepLinkPlugin.note(url)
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
            register: { [weak splash] bridge, dispatcher, context in
                try GeneratedPlugins.register(bridge, dispatcher, context)
                try dispatcher.register(SplashPlugin { splash?.ready() }, on: bridge)
                try dispatcher.register(SessionInstallPlugin(), on: bridge)
                try dispatcher.register(DeepLinkPlugin(), on: bridge)
                try dispatcher.register(ReceiptCameraPlugin(context: context), on: bridge)
                try dispatcher.register(ReceiptFilePlugin(context: context), on: bridge)
            }
        )
    }

    func sceneDidDisconnect(_: UIScene) {
        (window?.rootViewController as? LeptosKitApplicationController)?.close()
        splash?.close()
        splash = nil
        window = nil
    }
}

/// Nest's arrival, in a window over the app while it starts.
///
/// The launch screen is the resting mark on the same ground, so the first frame
/// here continues it. Nest wakes, tosses the coin, catches it and the name
/// appears. The render server plays the layers, so they stay smooth while the
/// main thread loads the app underneath. The window leaves once the guest has a
/// screen to show and the mark is complete, or after `patience` when the guest
/// never answers.
///
/// The artwork and its timing are assets/splash.json, which
/// tools/brand/splash.cjs writes for this player and for Android.
@MainActor
private final class SplashController: UIViewController {
    private static let ground = UIColor(red: 26 / 255, green: 21 / 255, blue: 48 / 255, alpha: 1)
    private static let patience: TimeInterval = 8
    private static let headStart: TimeInterval = 0.034
    /// iOS fades its launch image into the first frame. Nest rests until it
    /// has, or two of them show at once.
    private static let fade: TimeInterval = 0.25
    private static let settle: TimeInterval = 0.05
    private static let closing: TimeInterval = 0.32
    /// When the closing circle reaches the status bar.
    private static let uncovered: TimeInterval = 0.1
    private static let farewell: TimeInterval = 0.38
    /// The whole animation plays once per process. Later scenes only cover the load.
    private static var played = false

    private let first: Bool
    private let animated: Bool
    private let art: SplashArt?
    private let floor = UIView()
    private let nest = UIView()
    private let word = UIView()
    private var window: UIWindow?
    private weak var app: UIWindow?
    private var startApp: (() -> Void)?
    private var started: CFTimeInterval = 0
    private var appReady = false
    private var leaving = false
    private var showsAppBar = false

    init(over app: UIWindow, in scene: UIWindowScene, startApp: @escaping () -> Void) {
        first = !Self.played
        animated = first && !UIAccessibility.isReduceMotionEnabled
        art = SplashArt.load()
        self.app = app
        self.startApp = startApp
        super.init(nibName: nil, bundle: nil)
        Self.played = true

        let window = UIWindow(windowScene: scene)
        window.windowLevel = .normal + 1
        window.backgroundColor = .clear
        window.accessibilityElementsHidden = true
        window.rootViewController = self
        window.isHidden = false
        self.window = window
    }

    required init?(coder _: NSCoder) { nil }

    /// Light on the ground, then whatever the app asks for as it is uncovered.
    override var preferredStatusBarStyle: UIStatusBarStyle {
        showsAppBar ? app?.rootViewController?.preferredStatusBarStyle ?? .default : .lightContent
    }

    override var supportedInterfaceOrientations: UIInterfaceOrientationMask {
        app?.rootViewController?.supportedInterfaceOrientations ?? super.supportedInterfaceOrientations
    }

    override func viewDidLoad() {
        super.viewDidLoad()
        floor.backgroundColor = Self.ground
        floor.frame = view.bounds
        floor.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        view.addSubview(floor)
        for (part, parent) in [(word, floor), (nest, view as UIView)] {
            parent.addSubview(part)
            part.autoresizingMask = [
                .flexibleTopMargin, .flexibleBottomMargin, .flexibleLeftMargin, .flexibleRightMargin,
            ]
        }
    }

    override func viewDidLayoutSubviews() {
        super.viewDidLayoutSubviews()
        guard started == 0, view.bounds.width > 0 else { return }
        started = CACurrentMediaTime() + (animated ? Self.fade : 0)
        play()
        after(Self.patience) { $0.leave() }
        // Behind the first frames: creating the app blocks this thread, and
        // Nest is already moving by then.
        after(Self.headStart) {
            $0.startApp?()
            $0.startApp = nil
        }
    }

    private func after(_ seconds: TimeInterval, _ step: @escaping @MainActor (SplashController) -> Void) {
        Task { [weak self] in
            try? await Task.sleep(for: .seconds(seconds))
            if let self { step(self) }
        }
    }

    /// The guest's first screen is on its way: let it draw, and let Nest finish.
    func ready() {
        guard !appReady else { return }
        appReady = true
        let complete = animated ? started + (art?.duration ?? 0) - CACurrentMediaTime() : 0
        after(max(complete, Self.settle)) { $0.leave() }
    }

    func close() {
        startApp = nil
        window?.isHidden = true
        window?.rootViewController = nil
        window = nil
    }

    private func play() {
        guard let art else { return }
        for part in [nest, word] {
            // The mark's box, in the middle of the screen like the launch image.
            part.bounds = CGRect(x: 0, y: 0, width: art.markPoints, height: art.markPoints)
            part.center = CGPoint(x: view.bounds.midX, y: view.bounds.midY)
        }
        let scale = art.markPoints / SplashArt.mark
        let place = CGAffineTransform(scaleX: scale, y: scale)
        for (part, layers) in [(nest, art.nest), (word, first ? art.word : [])] {
            let board = CALayer()
            board.anchorPoint = .zero
            board.setAffineTransform(place)
            for layer in layers { board.addSublayer(layer.make(at: animated ? started : nil)) }
            part.layer.addSublayer(board)
        }
    }

    /// The ground closes around Nest, who is left on the app for a moment and then gone.
    private func leave() {
        guard !leaving, let window else { return }
        leaving = true
        window.isUserInteractionEnabled = false
        after(Self.uncovered) {
            $0.showsAppBar = true
            $0.setNeedsStatusBarAppearanceUpdate()
        }
        guard !UIAccessibility.isReduceMotionEnabled, let art else {
            UIView.animate(withDuration: 0.2, animations: { window.alpha = 0 }, completion: { _ in self.close() })
            return
        }

        let risen = animated ? art.lift * art.markPoints / SplashArt.mark : 0
        let middle = CGPoint(x: view.bounds.midX, y: view.bounds.midY - risen)
        let reach = hypot(middle.x, view.bounds.height - middle.y)
        let circle = { (radius: CGFloat) in
            UIBezierPath(ovalIn: CGRect(
                x: middle.x - radius, y: middle.y - radius, width: radius * 2, height: radius * 2
            )).cgPath
        }
        let mask = CAShapeLayer()
        mask.path = circle(0.01)
        floor.layer.mask = mask
        let shut = CABasicAnimation(keyPath: "path")
        shut.fromValue = circle(reach)
        shut.toValue = circle(0.01)
        shut.duration = Self.closing
        shut.timingFunction = CAMediaTimingFunction(controlPoints: 0.6, 0, 0.3, 1)
        mask.add(shut, forKey: "shut")

        nest.layer.anchorPoint = CGPoint(x: 0.5, y: 0.5 - risen / art.markPoints)
        nest.layer.position = middle
        let vanish = CAKeyframeAnimation(keyPath: "transform.scale")
        vanish.values = [1, 1.07, 0]
        vanish.keyTimes = [0, 0.5, 1]
        vanish.timingFunctions = [
            CAMediaTimingFunction(controlPoints: 0.45, 0, 0.55, 1),
            CAMediaTimingFunction(controlPoints: 0.6, 0, 0.9, 0.5),
        ]
        vanish.duration = Self.farewell
        vanish.fillMode = .forwards
        vanish.isRemovedOnCompletion = false
        nest.layer.add(vanish, forKey: "vanish")
        after(Self.farewell) { $0.close() }
    }
}

/// What assets/splash.json holds: layers in the mark's own units, each with its
/// pivot, its tracks and its paths. `make` turns one into Core Animation layers.
private struct SplashArt: Decodable {
    /// The mark's box is 200 units square at the origin.
    static let mark: CGFloat = 200

    let markPoints: CGFloat
    /// Milliseconds until the mark, the name and the underline are complete.
    let end: Double
    /// How far Nest rises to make room for the name, in the mark's units.
    let lift: CGFloat
    let nest: [Layer]
    let word: [Layer]

    var duration: TimeInterval { end / 1000 }

    static func load() -> SplashArt? {
        guard let url = Bundle.main.url(forResource: "splash", withExtension: "json", subdirectory: "assets"),
              let data = try? Data(contentsOf: url)
        else { return nil }
        return try? JSONDecoder().decode(SplashArt.self, from: data)
    }

    struct Idle: Decodable {
        let from: Double
        let half: Double
        let scaleY: Double
    }

    struct Path: Decodable {
        let d: String
        let fill: String?
        let stroke: String?
        let width: CGFloat?
    }

    struct Layer: Decodable {
        let id: String
        let pivot: [Double]?
        /// Each step is its time in milliseconds, its value, and the four
        /// control points of the easing towards it.
        let tracks: [String: [[Double]]]
        let idle: Idle?
        let paths: [Path]
        let children: [Layer]

        /// Moves and turns on one layer and scales on another inside it, so a
        /// coin seen edge on never loses its angle. `start` is nil at rest.
        @MainActor
        func make(at start: CFTimeInterval?) -> CALayer {
            let (x, y) = (self.pivot?[0] ?? 0, self.pivot?[1] ?? 0)
            let mover = CALayer()
            let scaler = CALayer()
            for layer in [mover, scaler] {
                layer.anchorPoint = .zero
                layer.name = id
            }
            mover.position = CGPoint(x: x, y: y)
            scaler.bounds.origin = mover.position
            mover.addSublayer(scaler)

            let shapes = paths.map(\.shape)
            shapes.forEach(scaler.addSublayer)
            for child in children { scaler.addSublayer(child.make(at: start)) }

            guard let start else {
                mover.opacity = Float(tracks["alpha"]?.last?[1] ?? 1)
                if tracks["scaleX"]?.last?[1] == 0 { mover.isHidden = true }
                return mover
            }

            animate(mover, "position.x", "x", from: start) { $0 + x }
            animate(mover, "position.y", "y", from: start) { $0 + y }
            animate(mover, "transform.rotation.z", "rotation", from: start) { $0 * .pi / 180 }
            animate(mover, "opacity", "alpha", from: start) { $0 }
            animate(scaler, "transform.scale.x", "scaleX", from: start) { $0 }
            animate(scaler, "transform.scale.y", "scaleY", from: start) { $0 }
            for shape in shapes { animate(shape, "strokeEnd", "draw", from: start) { $0 } }

            if let idle {
                let breath = CABasicAnimation(keyPath: "transform.scale.y")
                breath.fromValue = 1
                breath.toValue = idle.scaleY
                breath.duration = idle.half / 1000
                breath.beginTime = start + idle.from / 1000
                breath.timingFunction = CAMediaTimingFunction(name: .easeInEaseOut)
                breath.autoreverses = true
                breath.repeatCount = .infinity
                scaler.add(breath, forKey: "idle")
            }
            return mover
        }

        private func animate(
            _ layer: CALayer, _ keyPath: String, _ track: String,
            from start: CFTimeInterval, _ value: (Double) -> Double
        ) {
            guard let steps = tracks[track], let first = steps.first?[0], let last = steps.last?[0], last > first
            else { return }
            let animation = CAKeyframeAnimation(keyPath: keyPath)
            animation.values = steps.map { value($0[1]) }
            animation.keyTimes = steps.map { NSNumber(value: ($0[0] - first) / (last - first)) }
            animation.timingFunctions = steps.dropFirst().map {
                CAMediaTimingFunction(controlPoints: Float($0[2]), Float($0[3]), Float($0[4]), Float($0[5]))
            }
            animation.beginTime = start + first / 1000
            animation.duration = (last - first) / 1000
            animation.fillMode = .both
            animation.isRemovedOnCompletion = false
            layer.add(animation, forKey: keyPath)
        }
    }
}

private extension SplashArt.Path {
    @MainActor
    var shape: CAShapeLayer {
        let layer = CAShapeLayer()
        layer.path = outline
        layer.fillColor = fill.flatMap(Self.color)
        layer.strokeColor = stroke.flatMap(Self.color)
        layer.lineWidth = width ?? 0
        layer.lineCap = .round
        layer.contentsScale = UITraitCollection.current.displayScale
        return layer
    }

    /// The generator writes a letter for every segment: absolute M, L, Q, C and Z.
    private var outline: CGPath {
        let path = CGMutablePath()
        var rest = d[...]
        while let command = rest.popFirst() {
            let end = rest.firstIndex(where: \.isLetter) ?? rest.endIndex
            let numbers = rest[..<end].split(separator: " ").compactMap { Double($0) }
            rest = rest[end...]
            let points = stride(from: 0, to: numbers.count - 1, by: 2).map {
                CGPoint(x: numbers[$0], y: numbers[$0 + 1])
            }
            switch (command, points.count) {
            case ("M", 1): path.move(to: points[0])
            case ("L", 1): path.addLine(to: points[0])
            case ("Q", 2): path.addQuadCurve(to: points[1], control: points[0])
            case ("C", 3): path.addCurve(to: points[2], control1: points[0], control2: points[1])
            default: path.closeSubpath()
            }
        }
        return path
    }

    private static func color(_ hex: String) -> CGColor? {
        guard let value = UInt32(hex.dropFirst(), radix: 16) else { return nil }
        return UIColor(
            red: CGFloat(value >> 16 & 0xFF) / 255, green: CGFloat(value >> 8 & 0xFF) / 255,
            blue: CGFloat(value & 0xFF) / 255, alpha: 1
        ).cgColor
    }
}

/// What the guest calls, once, when a real screen has replaced its loading one.
@MainActor
private final class SplashPlugin: NativePlugin {
    let name = "splash"
    let methods: [UInt32] = [0]
    private let ready: () -> Void

    init(ready: @escaping () -> Void) {
        self.ready = ready
    }

    func invoke(method: UInt32, payload: NativeBuffer) async throws -> Data {
        guard method == 0, payload.count == 0 else { throw PluginError.invalidArgument }
        ready()
        return Data()
    }
}

/// One bounded receipt file: picked into app storage, then streamed to the
/// server's private upload capability when the person keeps it.
///
/// Files that fit one bridge reply still arrive as bytes, so small receipts
/// take the same path they always did. Larger files cross as a token and
/// their bytes never enter the guest. The picker owns the copy only until
/// the upload finishes.
@MainActor
private final class ReceiptFilePlugin: NSObject, NativePlugin {
    let name = "receipt-file"
    let methods: [UInt32] = [0, 1, 2]

    private nonisolated(unsafe) static let smallBytes = 4 * 1024 * 1024
    private nonisolated(unsafe) static let maxBytes = 12 * 1024 * 1024
    private nonisolated(unsafe) static let maxNameBytes = 4096
    private nonisolated(unsafe) static let maxMimeBytes = 256
    private nonisolated(unsafe) static let chunkBytes = 65536
    private nonisolated(unsafe) static let tokenPattern = try! NSRegularExpression(pattern: "^[A-Za-z0-9._-]{1,128}$")

    private let context: NativePluginContext
    private var closed = false
    private var busy = false
    private var picker: UIDocumentPickerViewController?
    private var selection: CheckedContinuation<URL, Error>?
    private var selectionID: UUID?

    init(context: NativePluginContext) {
        self.context = context
    }

    func invoke(method: UInt32, payload: NativeBuffer) async throws -> Data {
        guard !closed else { throw PluginError.cancelled }
        let request = payload.withUnsafeBytes { Data($0) }
        switch method {
        case 0:
            let limit = try readLimit(request)
            return try await pick(limit: limit)
        case 1:
            let upload = try decodeUpload(request)
            try await stream(upload)
            return Self.littleEndian(UInt64(upload.size))
        case 2:
            let token = try decodeToken(request)
            try forget(token)
            return Data()
        default:
            throw PluginError.unavailable
        }
    }

    func close() {
        closed = true
        finish(.failure(PluginError.cancelled))
    }

    // MARK: picking

    private func readLimit(_ request: Data) throws -> Int {
        guard request.count == 4 else { throw PluginError.invalidArgument }
        let limit = Int(UInt32(littleEndian: request.withUnsafeBytes { $0.loadUnaligned(as: UInt32.self) }))
        guard limit >= 0, limit <= Self.maxBytes else { throw PluginError.tooLarge }
        return limit
    }

    private func pick(limit: Int) async throws -> Data {
        guard !busy else { throw PluginError.busy }
        busy = true
        defer {
            busy = false
            picker = nil
            selection = nil
            selectionID = nil
        }
        let owner = try context.requirePresentationOwner()
        guard owner.presentedViewController == nil else { throw PluginError.busy }

        let picker = UIDocumentPickerViewController(forOpeningContentTypes: [.data], asCopy: false)
        picker.allowsMultipleSelection = false
        picker.delegate = self
        self.picker = picker
        let identifier = UUID()
        selectionID = identifier

        let url = try await withTaskCancellationHandler {
            try await withCheckedThrowingContinuation { continuation in
                selection = continuation
                owner.present(picker, animated: true)
                picker.presentationController?.delegate = self
            }
        } onCancel: {
            Task { @MainActor [weak self] in
                guard let self, self.selectionID == identifier else { return }
                self.finish(.failure(PluginError.cancelled))
            }
        }
        try Task.checkCancellation()
        guard !closed else { throw PluginError.cancelled }

        let picked = try await Task.detached(priority: .userInitiated) {
            try Self.copy(url, limit: limit)
        }.value
        try Task.checkCancellation()
        guard !closed else { throw PluginError.cancelled }
        return picked
    }

    private func finish(_ result: Result<URL, Error>) {
        guard let selection else { return }
        self.selection = nil
        selectionID = nil
        picker?.delegate = nil
        if let picker, picker.presentingViewController != nil {
            picker.dismiss(animated: true) { selection.resume(with: result) }
        } else {
            selection.resume(with: result)
        }
        picker = nil
    }

    private nonisolated static func copy(_ url: URL, limit: Int) throws -> Data {
        let values = try url.resourceValues(forKeys: [.fileSizeKey, .contentTypeKey])
        let name = url.lastPathComponent
        let mime = values.contentType?.preferredMIMEType ?? ""
        let scoped = url.startAccessingSecurityScopedResource()
        defer {
            if scoped {
                url.stopAccessingSecurityScopedResource()
            }
        }

        let coordinator = NSFileCoordinator()
        var coordinationError: NSError?
        var result: Result<Data, Error> = .failure(PluginError.native)
        coordinator.coordinate(readingItemAt: url, options: [], error: &coordinationError) { coordinated in
            result = Result {
                try copyCoordinated(coordinated, name: name, mime: mime, limit: limit)
            }
        }
        if let coordinationError {
            throw coordinationError
        }
        return try result.get()
    }

    private nonisolated static func copyCoordinated(
        _ url: URL,
        name: String,
        mime: String,
        limit: Int
    ) throws -> Data {
        let descriptor = url.withUnsafeFileSystemRepresentation { path -> Int32 in
            guard let path else { return -1 }
            return open(path, O_RDONLY | O_CLOEXEC | O_NOFOLLOW | O_NONBLOCK)
        }
        guard descriptor >= 0 else {
            throw errno == EACCES || errno == EPERM ? PluginError.permissionDenied : PluginError.native
        }
        let handle = FileHandle(fileDescriptor: descriptor, closeOnDealloc: true)
        defer { try? handle.close() }
        var attributes = stat()
        guard fstat(descriptor, &attributes) == 0 else { throw PluginError.native }
        guard attributes.st_mode & S_IFMT == S_IFREG else { throw PluginError.invalidArgument }
        let size = Int(attributes.st_size)
        let nameData = Data(name.utf8)
        let mimeData = Data(mime.utf8)
        guard !nameData.isEmpty,
              nameData.count <= Self.maxNameBytes,
              mimeData.count <= Self.maxMimeBytes
        else { throw PluginError.invalidArgument }
        if size > limit {
            return Self.encodeTooLarge(name: name, mime: mime, size: size)
        }
        if size <= 0 {
            throw PluginError.invalidArgument
        }

        if size <= Self.smallBytes {
            var bytes = Data()
            while true {
                try Task.checkCancellation()
                let chunk = try handle.read(upToCount: min(Self.chunkBytes, size - bytes.count + 1)) ?? Data()
                if chunk.isEmpty {
                    break
                }
                guard chunk.count <= size - bytes.count else { throw PluginError.tooLarge }
                bytes.append(chunk)
            }
            guard bytes.count == size else { throw PluginError.native }
            return Self.encodeBytes(name: name, mime: mime, bytes: bytes)
        }

        let directory = FileManager.default.temporaryDirectory
            .appendingPathComponent("receipt-file", isDirectory: true)
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        let extensionName = extensionOf(name: name, mime: mime)
        let token = "\(UUID().uuidString).\(extensionName)"
        let destination = directory.appendingPathComponent(token)
        guard FileManager.default.createFile(atPath: destination.path, contents: nil) else {
            throw PluginError.native
        }
        do {
            let output = try FileHandle(forWritingTo: destination)
            defer { try? output.close() }
            var written = 0
            while true {
                try Task.checkCancellation()
                let chunk = try handle.read(upToCount: min(Self.chunkBytes, limit - written + 1)) ?? Data()
                if chunk.isEmpty {
                    break
                }
                guard chunk.count <= limit - written else { throw PluginError.tooLarge }
                try output.write(contentsOf: chunk)
                written += chunk.count
            }
            guard written == size else { throw PluginError.native }
            return Self.encodeStaged(name: name, mime: mime, size: size, token: token)
        } catch {
            try? FileManager.default.removeItem(at: destination)
            throw error
        }
    }

    private nonisolated static func extensionOf(name: String, mime: String) -> String {
        let candidate = (name as NSString).pathExtension.lowercased()
        if candidate.count >= 1, candidate.count <= 8,
           candidate.allSatisfy({ $0.isLetter || $0.isNumber })
        {
            return candidate
        }
        switch mime {
        case "image/jpeg": return "jpg"
        case "image/png": return "png"
        case "application/pdf": return "pdf"
        default: return "bin"
        }
    }

    // MARK: upload

    private struct Upload {
        let origin: String
        let url: String
        let token: String
        let size: Int
    }

    private func decodeUpload(_ request: Data) throws -> Upload {
        var reader = WireReader(request)
        let origin = try reader.text(max: Self.maxNameBytes)
        let url = try reader.text(max: Self.maxNameBytes)
        let token = try reader.text(max: Self.maxNameBytes)
        let size = try Int(reader.u64())
        guard reader.done, size > 0, size <= Self.maxBytes, validToken(token) else {
            throw PluginError.invalidArgument
        }
        return Upload(origin: origin, url: url, token: token, size: size)
    }

    private func decodeToken(_ request: Data) throws -> String {
        var reader = WireReader(request)
        let token = try reader.text(max: Self.maxNameBytes)
        guard reader.done, validToken(token) else { throw PluginError.invalidArgument }
        return token
    }

    private func stream(_ upload: Upload) async throws {
        let destination = try destinationURL(upload.url, origin: upload.origin)
        let file = directory().appendingPathComponent(upload.token)
        let values = try file.resourceValues(forKeys: [.isRegularFileKey, .fileSizeKey])
        guard values.isRegularFile == true, values.fileSize == upload.size else {
            throw PluginError.invalidArgument
        }
        var request = URLRequest(url: destination)
        request.httpMethod = "POST"
        request.setValue("application/octet-stream", forHTTPHeaderField: "Content-Type")
        request.timeoutInterval = 60
        let (_, response) = try await URLSession.shared.upload(for: request, fromFile: file)
        guard let http = response as? HTTPURLResponse, http.statusCode == 200 || http.statusCode == 204 else {
            throw PluginError.native
        }
    }

    private func destinationURL(_ raw: String, origin: String) throws -> URL {
        guard let allowed = URLComponents(string: origin),
              let destination = URLComponents(string: raw),
              let allowedScheme = allowed.scheme,
              let destinationScheme = destination.scheme,
              allowedScheme == destinationScheme,
              allowed.host?.lowercased() == destination.host?.lowercased(),
              effectivePort(allowed) == effectivePort(destination),
              destination.path == "/api/storage/v1/blob"
        else { throw PluginError.invalidArgument }
        if destinationScheme != "https" {
            let host = destination.host?.lowercased()
            guard destinationScheme == "http",
                  host == "localhost" || host == "127.0.0.1" || host == "::1"
            else { throw PluginError.invalidArgument }
        }
        let query = Dictionary(
            uniqueKeysWithValues: (destination.queryItems ?? []).map { ($0.name, $0.value ?? "") }
        )
        guard query["method"] == "upload", query["storage"] == "private", query["key"] != nil, let url = destination.url else { throw PluginError.invalidArgument }
        return url
    }

    private func effectivePort(_ components: URLComponents) -> Int? {
        if let port = components.port {
            return port
        }
        switch components.scheme {
        case "https": return 443
        case "http": return 80
        default: return nil
        }
    }

    private func forget(_ token: String) throws {
        guard validToken(token) else { throw PluginError.invalidArgument }
        let file = directory().appendingPathComponent(token)
        guard file.deletingLastPathComponent().standardizedFileURL == directory().standardizedFileURL else {
            throw PluginError.invalidArgument
        }
        try? FileManager.default.removeItem(at: file)
    }

    private func directory() -> URL {
        FileManager.default.temporaryDirectory
            .appendingPathComponent("receipt-file", isDirectory: true)
    }

    private func validToken(_ token: String) -> Bool {
        guard !token.contains(".."), token.utf8.count <= 128 else { return false }
        let range = NSRange(token.startIndex ..< token.endIndex, in: token)
        return Self.tokenPattern.firstMatch(in: token, range: range) != nil
    }

    // MARK: wire

    private nonisolated static func encodeBytes(name: String, mime: String, bytes: Data) -> Data {
        var reply = Data()
        reply.append(Self.littleEndian(UInt32(0)))
        Self.appendText(name, to: &reply)
        Self.appendText(mime, to: &reply)
        reply.append(Self.littleEndian(UInt64(bytes.count)))
        reply.append(Self.littleEndian(UInt32(bytes.count)))
        reply.append(bytes)
        return reply
    }

    private nonisolated static func encodeStaged(name: String, mime: String, size: Int, token: String) -> Data {
        var reply = Data()
        reply.append(Self.littleEndian(UInt32(1)))
        Self.appendText(name, to: &reply)
        Self.appendText(mime, to: &reply)
        reply.append(Self.littleEndian(UInt64(size)))
        Self.appendText(token, to: &reply)
        return reply
    }

    private nonisolated static func encodeTooLarge(name: String, mime: String, size: Int) -> Data {
        var reply = Data()
        reply.append(Self.littleEndian(UInt32(2)))
        Self.appendText(name, to: &reply)
        Self.appendText(mime, to: &reply)
        reply.append(Self.littleEndian(UInt64(size)))
        return reply
    }

    private nonisolated static func appendText(_ text: String, to data: inout Data) {
        let bytes = Data(text.utf8)
        data.append(Self.littleEndian(UInt32(bytes.count)))
        data.append(bytes)
    }

    private nonisolated static func littleEndian(_ value: UInt32) -> Data {
        var value = value.littleEndian
        return withUnsafeBytes(of: &value) { Data($0) }
    }

    private nonisolated static func littleEndian(_ value: UInt64) -> Data {
        var value = value.littleEndian
        return withUnsafeBytes(of: &value) { Data($0) }
    }
}

extension ReceiptFilePlugin: UIDocumentPickerDelegate, UIAdaptivePresentationControllerDelegate {
    func documentPicker(_ controller: UIDocumentPickerViewController, didPickDocumentsAt urls: [URL]) {
        guard controller === picker else { return }
        guard urls.count == 1, let url = urls.first else {
            finish(.failure(PluginError.invalidArgument))
            return
        }
        finish(.success(url))
    }

    func documentPickerWasCancelled(_ controller: UIDocumentPickerViewController) {
        guard controller === picker else { return }
        finish(.failure(PluginError.cancelled))
    }

    func presentationControllerDidDismiss(_ presentationController: UIPresentationController) {
        guard presentationController.presentedViewController === picker else { return }
        finish(.failure(PluginError.cancelled))
    }
}

private struct WireReader {
    let data: Data
    var offset = 0
    init(_ data: Data) {
        self.data = data
    }

    var done: Bool {
        offset == data.count
    }

    mutating func u32() throws -> UInt32 {
        guard offset + 4 <= data.count else { throw PluginError.invalidArgument }
        let value = data[offset ..< offset + 4].withUnsafeBytes {
            UInt32(littleEndian: $0.loadUnaligned(as: UInt32.self))
        }
        offset += 4
        return value
    }

    mutating func u64() throws -> UInt64 {
        let low = try UInt64(u32())
        let high = try UInt64(u32())
        return low | (high << 32)
    }

    mutating func text(max: Int) throws -> String {
        let length = try Int(u32())
        guard length > 0, length <= max, offset + length <= data.count,
              let text = String(data: data[offset ..< offset + length], encoding: .utf8)
        else { throw PluginError.invalidArgument }
        offset += length
        return text
    }
}

/// Method 0 takes one photo and method 1 opens the live receipt scanner.
/// Methods 2 to 4 scan a document of several pages: 2 opens VisionKit's
/// document camera and replies with the page count, 3 replies with one page's
/// JPEG by index so no reply carries more than one page, and 4 forgets the
/// pages.
@MainActor
private final class ReceiptCameraPlugin: NSObject, NativePlugin {
    let name = "receipt-camera"
    let methods: [UInt32] = [0, 1, 2, 3, 4]
    private let context: NativePluginContext
    private var closed = false
    private var busy = false
    private var chooser: UIViewController?
    private var selection: CheckedContinuation<Data, Error>?
    private var scanned: [UIImage] = []
    private var pages: [Data] = []

    init(context: NativePluginContext) {
        self.context = context
    }

    func invoke(method: UInt32, payload: NativeBuffer) async throws -> Data {
        guard methods.contains(method) else { throw PluginError.invalidArgument }
        if method == 3 {
            let request = payload.withUnsafeBytes { Data($0) }
            guard request.count == 1, let index = request.first.map(Int.init), index < pages.count
            else { throw PluginError.invalidArgument }
            return pages[index]
        }
        guard payload.count == 0 else { throw PluginError.invalidArgument }
        if method == 4 {
            pages = []
            return Data()
        }
        guard !closed else { throw PluginError.cancelled }
        guard !busy else { throw PluginError.busy }
        let live = method == 1
        let document = method == 2
        if document {
            pages = []
            scanned = []
            guard VNDocumentCameraViewController.isSupported else { throw PluginError.unavailable }
        } else if live {
            #if targetEnvironment(simulator)
                throw PluginError.unavailable
            #else
                guard DataScannerViewController.isSupported else { throw PluginError.unavailable }
            #endif
        } else {
            guard UIImagePickerController.isSourceTypeAvailable(.camera) else { throw PluginError.unavailable }
        }
        busy = true
        defer { busy = false }

        let authorized =
            switch AVCaptureDevice.authorizationStatus(for: .video) {
            case .authorized: true
            case .notDetermined: await AVCaptureDevice.requestAccess(for: .video)
            default: false
            }
        guard authorized else { throw PluginError.permissionDenied }
        guard !closed, !Task.isCancelled else { throw PluginError.cancelled }
        let owner = try context.requirePresentationOwner()
        guard owner.presentedViewController == nil else { throw PluginError.busy }
        let controller: UIViewController
        if document {
            let camera = VNDocumentCameraViewController()
            camera.delegate = self
            controller = camera
        } else if live {
            guard DataScannerViewController.isAvailable else { throw PluginError.unavailable }
            controller = LiveReceiptCameraController { [weak self] camera, result in
                self?.finish(result, from: camera)
            }
        } else {
            let picker = UIImagePickerController()
            picker.sourceType = .camera
            picker.delegate = self
            controller = picker
        }
        chooser = controller

        let result = try await withTaskCancellationHandler {
            try await withCheckedThrowingContinuation { continuation in
                selection = continuation
                owner.present(controller, animated: true)
                controller.presentationController?.delegate = self
            }
        } onCancel: {
            Task { @MainActor [weak self, weak controller] in
                guard let controller else { return }
                self?.finish(.failure(PluginError.cancelled), from: controller)
            }
        }
        guard !closed, !Task.isCancelled else { throw PluginError.cancelled }
        guard document else { return result }
        let images = scanned
        scanned = []
        var kept: [Data] = []
        for image in images.prefix(Self.maximumPages) {
            guard let jpeg = Self.pageJPEG(image) else { throw PluginError.native }
            kept.append(jpeg)
            // Keep the app responsive while a long scan is encoded.
            await Task.yield()
            guard !closed, !Task.isCancelled else { throw PluginError.cancelled }
        }
        guard !kept.isEmpty else { throw PluginError.cancelled }
        pages = kept
        return Data([UInt8(kept.count)])
    }

    func close() {
        closed = true
        pages = []
        scanned = []
        finish(.failure(PluginError.cancelled))
    }

    /// The most pages one scan keeps, as in the app's `openbudget_scan::MAX_PAGES`.
    private static let maximumPages = 40
    /// Sharp enough to read, small enough for 40 pages in one PDF.
    private static let pageLongSide: CGFloat = 1600

    /// One upright page as a JPEG at most `pageLongSide` pixels on its long side.
    private static func pageJPEG(_ image: UIImage) -> Data? {
        let width = image.size.width * image.scale
        let height = image.size.height * image.scale
        let longSide = max(width, height)
        guard longSide > 0 else { return nil }
        let ratio = min(1, pageLongSide / longSide)
        let target = CGSize(
            width: max(1, (width * ratio).rounded()),
            height: max(1, (height * ratio).rounded())
        )
        let format = UIGraphicsImageRendererFormat()
        format.scale = 1
        format.opaque = true
        let page = UIGraphicsImageRenderer(size: target, format: format).image { _ in
            image.draw(in: CGRect(origin: .zero, size: target))
        }
        guard let bytes = page.jpegData(compressionQuality: 0.7),
              bytes.count <= ReceiptScanImage.maximumJPEGSize
        else { return nil }
        return bytes
    }

    func imagePickerControllerDidCancel(_ picker: UIImagePickerController) {
        finish(.failure(PluginError.cancelled), from: picker)
    }

    func presentationControllerDidDismiss(_ presentation: UIPresentationController) {
        finish(.failure(PluginError.cancelled), from: presentation.presentedViewController)
    }

    func imagePickerController(
        _ picker: UIImagePickerController,
        didFinishPickingMediaWithInfo info: [UIImagePickerController.InfoKey: Any]
    ) {
        guard let image = info[.originalImage] as? UIImage,
              let bytes = image.jpegData(compressionQuality: 0.85)
        else {
            finish(.failure(PluginError.native), from: picker)
            return
        }
        guard bytes.count <= ReceiptScanImage.maximumJPEGSize else {
            finish(.failure(PluginError.tooLarge), from: picker)
            return
        }
        finish(.success(bytes), from: picker)
    }

    private func finish(_ result: Result<Data, Error>, from controller: UIViewController? = nil) {
        guard let chooser, controller == nil || chooser === controller, let selection else { return }
        self.chooser = nil
        self.selection = nil
        (chooser as? LiveReceiptCameraController)?.stop()
        if chooser.presentingViewController != nil {
            chooser.dismiss(animated: !closed) { selection.resume(with: result) }
        } else {
            selection.resume(with: result)
        }
    }
}

extension ReceiptCameraPlugin: UIImagePickerControllerDelegate, UINavigationControllerDelegate {}
extension ReceiptCameraPlugin: UIAdaptivePresentationControllerDelegate {}

extension ReceiptCameraPlugin: @preconcurrency VNDocumentCameraViewControllerDelegate {
    func documentCameraViewController(
        _ controller: VNDocumentCameraViewController,
        didFinishWith scan: VNDocumentCameraScan
    ) {
        // The camera has already found each page's edges and straightened it.
        scanned = (0 ..< min(scan.pageCount, Self.maximumPages)).map { scan.imageOfPage(at: $0) }
        finish(.success(Data()), from: controller)
    }

    func documentCameraViewControllerDidCancel(_ controller: VNDocumentCameraViewController) {
        finish(.failure(PluginError.cancelled), from: controller)
    }

    func documentCameraViewController(
        _ controller: VNDocumentCameraViewController,
        didFailWithError _: Error
    ) {
        finish(.failure(PluginError.native), from: controller)
    }
}

@MainActor
private final class LiveReceiptCameraController: UIViewController, DataScannerViewControllerDelegate {
    private static let framingHint = "Fit the whole document inside the guide"
    private let scanner = DataScannerViewController(
        recognizedDataTypes: [.barcode(symbologies: [.qr]), .text()],
        qualityLevel: .balanced,
        recognizesMultipleItems: true,
        isHighFrameRateTrackingEnabled: true,
        isPinchToZoomEnabled: true,
        isGuidanceEnabled: false,
        isHighlightingEnabled: false
    )
    private let complete: (LiveReceiptCameraController, Result<Data, Error>) -> Void
    private let status = UILabel()
    private let close = UIButton(type: .system)
    private let shutter = UIButton(type: .system)
    private let controls = UIStackView()
    private let guideOutline = CAShapeLayer()
    private let qrOutline = CAShapeLayer()
    private var guide = CGRect.zero
    private var gate = ReceiptCaptureGate()
    private var observations: Task<Void, Never>?
    private var capture: Task<Void, Never>?
    private var appeared = false
    private var needsRetry = false
    private var announcedQR = false

    init(complete: @escaping (LiveReceiptCameraController, Result<Data, Error>) -> Void) {
        self.complete = complete
        super.init(nibName: nil, bundle: nil)
        modalPresentationStyle = .fullScreen
    }

    @available(*, unavailable)
    required init?(coder _: NSCoder) {
        fatalError("Use init(complete:)")
    }

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .black
        scanner.delegate = self
        addChild(scanner)
        scanner.view.frame = view.bounds
        scanner.view.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        view.addSubview(scanner.view)
        scanner.didMove(toParent: self)

        guideOutline.fillColor = UIColor.clear.cgColor
        guideOutline.strokeColor = UIColor.white.cgColor
        guideOutline.lineWidth = 2
        guideOutline.shadowColor = UIColor.black.cgColor
        guideOutline.shadowOpacity = 0.8
        guideOutline.shadowRadius = 2
        guideOutline.shadowOffset = .zero
        scanner.overlayContainerView.layer.addSublayer(guideOutline)

        qrOutline.fillColor = UIColor.clear.cgColor
        qrOutline.strokeColor = UIColor.systemMint.cgColor
        qrOutline.lineWidth = 3
        qrOutline.lineJoin = .round
        qrOutline.shadowColor = UIColor.black.cgColor
        qrOutline.shadowOpacity = 0.8
        qrOutline.shadowRadius = 2
        qrOutline.shadowOffset = .zero
        scanner.overlayContainerView.layer.addSublayer(qrOutline)

        var closeStyle = UIButton.Configuration.filled()
        closeStyle.image = UIImage(systemName: "xmark")
        closeStyle.baseBackgroundColor = .black
        closeStyle.baseForegroundColor = .white
        closeStyle.cornerStyle = .capsule
        close.configuration = closeStyle
        close.accessibilityLabel = "Close camera"
        close.addAction(
            UIAction { [weak self] _ in
                guard let self else { return }
                self.complete(self, .failure(PluginError.cancelled))
            }, for: .touchUpInside
        )

        status.text = Self.framingHint
        status.font = .preferredFont(forTextStyle: .subheadline)
        status.adjustsFontForContentSizeCategory = true
        status.textColor = .white
        status.textAlignment = .center
        status.numberOfLines = 0

        var shutterStyle = UIButton.Configuration.filled()
        shutterStyle.title = "Capture"
        shutterStyle.image = UIImage(systemName: "camera.fill")
        shutterStyle.imagePadding = 8
        shutterStyle.baseBackgroundColor = .white
        shutterStyle.baseForegroundColor = .black
        shutterStyle.cornerStyle = .capsule
        shutter.configuration = shutterStyle
        shutter.isEnabled = false
        shutter.addAction(UIAction { [weak self] _ in self?.takePhoto() }, for: .touchUpInside)

        controls.addArrangedSubview(status)
        controls.addArrangedSubview(shutter)
        controls.axis = .vertical
        controls.alignment = .center
        controls.spacing = 12
        controls.isLayoutMarginsRelativeArrangement = true
        controls.directionalLayoutMargins = .init(top: 12, leading: 16, bottom: 12, trailing: 16)
        controls.backgroundColor = .black
        controls.layer.cornerRadius = 22
        controls.translatesAutoresizingMaskIntoConstraints = false
        close.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(controls)
        view.addSubview(close)

        let safeArea = view.safeAreaLayoutGuide
        NSLayoutConstraint.activate([
            close.topAnchor.constraint(equalTo: safeArea.topAnchor, constant: 12),
            close.leadingAnchor.constraint(equalTo: safeArea.leadingAnchor, constant: 16),
            close.widthAnchor.constraint(greaterThanOrEqualToConstant: 44),
            close.heightAnchor.constraint(greaterThanOrEqualToConstant: 44),
            controls.centerXAnchor.constraint(equalTo: safeArea.centerXAnchor),
            controls.leadingAnchor.constraint(greaterThanOrEqualTo: safeArea.leadingAnchor, constant: 16),
            controls.trailingAnchor.constraint(lessThanOrEqualTo: safeArea.trailingAnchor, constant: -16),
            controls.bottomAnchor.constraint(equalTo: safeArea.bottomAnchor, constant: -12),
            shutter.heightAnchor.constraint(greaterThanOrEqualToConstant: 44),
        ])

        let notifications = NotificationCenter.default
        notifications.addObserver(
            self, selector: #selector(sceneWillDeactivate(_:)), name: UIScene.willDeactivateNotification, object: nil
        )
        notifications.addObserver(
            self, selector: #selector(sceneDidActivate(_:)), name: UIScene.didActivateNotification, object: nil
        )
    }

    override func viewDidLayoutSubviews() {
        super.viewDidLayoutSubviews()
        let overlay = scanner.overlayContainerView
        guideOutline.frame = overlay.bounds
        qrOutline.frame = overlay.bounds
        let safeFrame = view.safeAreaLayoutGuide.layoutFrame
        let frame = CGRect(
            x: safeFrame.minX + 24, y: close.frame.maxY + 16,
            width: max(0, safeFrame.width - 48), height: max(0, controls.frame.minY - close.frame.maxY - 32)
        )
        let nextGuide = scanner.view.convert(frame, from: view)
        if guide != nextGuide {
            guide = nextGuide
            gate.resetStability()
        }
        guideOutline.path = guide.isEmpty
            ? nil
            : CGPath(roundedRect: overlay.convert(guide, from: scanner.view), cornerWidth: 16, cornerHeight: 16, transform: nil)
    }

    override func viewDidAppear(_ animated: Bool) {
        super.viewDidAppear(animated)
        appeared = true
        startScanningIfVisible()
    }

    override func viewWillDisappear(_ animated: Bool) {
        super.viewWillDisappear(animated)
        appeared = false
        pauseScanning()
    }

    @objc private func sceneWillDeactivate(_ notification: Notification) {
        guard let scene = notification.object as? UIScene, scene === viewIfLoaded?.window?.windowScene else { return }
        pauseScanning()
    }

    @objc private func sceneDidActivate(_ notification: Notification) {
        guard let scene = notification.object as? UIScene, scene === viewIfLoaded?.window?.windowScene else { return }
        startScanningIfVisible()
    }

    private var isVisibleAndActive: Bool {
        appeared && viewIfLoaded?.window?.windowScene?.activationState == .foregroundActive
    }

    private func startScanningIfVisible() {
        guard isVisibleAndActive, !gate.isClosed, capture == nil, observations == nil else { return }
        do {
            if !scanner.isScanning {
                try scanner.startScanning()
            }
        } catch {
            complete(self, .failure(cameraError(for: error)))
            return
        }
        gate.resume()
        if !needsRetry {
            status.text = Self.framingHint
        }
        shutter.isEnabled = true
        let items = scanner.recognizedItems
        observations = Task { [weak self] in
            for await frame in items {
                guard !Task.isCancelled, let self, self.isVisibleAndActive else { return }
                self.updateFeedback(frame)
            }
        }
    }

    func stop() {
        gate.close()
        scanner.delegate = nil
        pauseScanning()
    }

    private func pauseScanning() {
        gate.pause()
        stopObserving()
        capture?.cancel()
        if scanner.isScanning {
            scanner.stopScanning()
        }
        shutter.isEnabled = false
    }

    private func stopObserving() {
        observations?.cancel()
        observations = nil
        qrOutline.path = nil
    }

    private func takePhoto() {
        guard isVisibleAndActive, capture == nil, scanner.isScanning, gate.beginCapture() else { return }
        stopObserving()
        shutter.isEnabled = false
        status.text = "Preparing photo…"
        needsRetry = false
        capture = Task { [weak self, scanner] in
            defer {
                self?.capture = nil
                self?.startScanningIfVisible()
            }
            do {
                try Task.checkCancellation()
                let photo = try await scanner.capturePhoto()
                try Task.checkCancellation()
                let image = try Self.orientedImage(photo)
                scanner.stopScanning()

                let processing = Task.detached(priority: .userInitiated) {
                    try ReceiptScanImage.encode(image)
                }
                let bytes = try await withTaskCancellationHandler {
                    try await processing.value
                } onCancel: {
                    processing.cancel()
                }
                try Task.checkCancellation()
                guard let self, self.isVisibleAndActive else { return }
                self.complete(self, .success(bytes))
            } catch {
                guard !Task.isCancelled, let self, self.isVisibleAndActive else { return }
                let failure = self.cameraError(for: error)
                if failure == .permissionDenied || failure == .unavailable {
                    self.complete(self, .failure(failure))
                } else {
                    self.needsRetry = true
                    self.status.text = "Couldn’t capture. Tap Capture to try again."
                }
            }
        }
    }

    private static func orientedImage(_ photo: UIImage) throws -> CIImage {
        guard let image = photo.ciImage ?? photo.cgImage.map(CIImage.init(cgImage:)) else {
            throw PluginError.native
        }
        let orientation: CGImagePropertyOrientation =
            switch photo.imageOrientation {
            case .up: .up
            case .down: .down
            case .left: .left
            case .right: .right
            case .upMirrored: .upMirrored
            case .downMirrored: .downMirrored
            case .leftMirrored: .leftMirrored
            case .rightMirrored: .rightMirrored
            @unknown default: .up
            }
        return image.oriented(orientation)
    }

    private func cameraError(for error: Error) -> PluginError {
        if let error = error as? PluginError {
            return error
        }
        if AVCaptureDevice.authorizationStatus(for: .video) != .authorized
            || (error as? DataScannerViewController.ScanningUnavailable) == .cameraRestricted
        {
            return .permissionDenied
        }
        if error is DataScannerViewController.ScanningUnavailable || !DataScannerViewController.isAvailable {
            return .unavailable
        }
        return .native
    }

    func dataScanner(
        _: DataScannerViewController,
        becameUnavailableWithError error: DataScannerViewController.ScanningUnavailable
    ) {
        guard !gate.isClosed, isVisibleAndActive else { return }
        complete(self, .failure(cameraError(for: error)))
    }

    private func updateFeedback(_ items: [RecognizedItem]) {
        let path = CGMutablePath()
        var hasText = false
        var textBounds: [CGRect] = []
        for item in items {
            switch item {
            case let .barcode(barcode):
                let bounds = barcode.bounds
                path.addLines(between: [bounds.topLeft, bounds.topRight, bounds.bottomRight, bounds.bottomLeft])
                path.closeSubpath()
            case let .text(text):
                hasText = true
                let characters = text.transcript.unicodeScalars.lazy.filter(CharacterSet.alphanumerics.contains)
                if characters.prefix(6).count == 6 {
                    let bounds = text.bounds
                    let points = [bounds.topLeft, bounds.topRight, bounds.bottomRight, bounds.bottomLeft]
                    let textPath = CGMutablePath()
                    textPath.addLines(between: points)
                    textBounds.append(textPath.boundingBox)
                }
            @unknown default:
                break
            }
        }
        qrOutline.path = path
        if gate.observe(textBounds: textBounds, within: guide, at: CACurrentMediaTime()) {
            takePhoto()
            return
        }
        let hint =
            if !path.isEmpty {
                "QR code detected"
            } else if gate.isHoldingStill {
                "Hold still to capture"
            } else if hasText {
                "Document text in view"
            } else {
                Self.framingHint
            }
        if !needsRetry, status.text != hint {
            status.text = hint
        }
        if !path.isEmpty, !announcedQR, UIAccessibility.isVoiceOverRunning {
            announcedQR = true
            UIAccessibility.post(notification: .announcement, argument: hint)
        }
    }
}

private struct ReceiptCaptureGate {
    private enum Phase {
        case paused, scanning, closed
    }

    private struct Candidate {
        let bounds: CGRect
        let firstSeen: TimeInterval
        var lastSeen: TimeInterval
        var samples = 1
    }

    private var phase = Phase.paused
    private var automaticCaptureAvailable = true
    private var candidate: Candidate?

    var isClosed: Bool {
        phase == .closed
    }

    var isHoldingStill: Bool {
        candidate != nil
    }

    mutating func resume() {
        if phase == .paused {
            phase = .scanning
        }
    }

    mutating func pause() {
        if phase == .scanning {
            phase = .paused
        }
        resetStability()
    }

    mutating func close() {
        phase = .closed
        resetStability()
    }

    mutating func resetStability() {
        candidate = nil
    }

    mutating func beginCapture() -> Bool {
        guard phase == .scanning else { return false }
        automaticCaptureAvailable = false
        pause()
        return true
    }

    mutating func observe(textBounds: [CGRect], within guide: CGRect, at time: TimeInterval) -> Bool {
        guard phase == .scanning, automaticCaptureAvailable else { return false }
        let text = textBounds.filter { !$0.isEmpty && $0.intersects(guide) }
        let bounds = text.reduce(CGRect.null) { $0.union($1) }
        let rows = text.map(\.midY)
        let rowSpacing = guide.height * 0.05
        guard text.count >= 3,
              text.allSatisfy(guide.insetBy(dx: 8, dy: 8).contains),
              bounds.width >= guide.width * 0.32, bounds.height >= guide.height * 0.18,
              let firstRow = rows.min(), let lastRow = rows.max(),
              rows.contains(where: { $0 >= firstRow + rowSpacing && $0 <= lastRow - rowSpacing })
        else {
            resetStability()
            return false
        }

        // Compare to the first frame so a slow pan cannot accumulate a stable hold.
        guard var current = candidate, time - current.lastSeen <= 0.4,
              abs(bounds.minX - current.bounds.minX) <= guide.width * 0.035,
              abs(bounds.maxX - current.bounds.maxX) <= guide.width * 0.035,
              abs(bounds.minY - current.bounds.minY) <= guide.height * 0.035,
              abs(bounds.maxY - current.bounds.maxY) <= guide.height * 0.035
        else {
            candidate = Candidate(bounds: bounds, firstSeen: time, lastSeen: time)
            return false
        }
        current.lastSeen = time
        current.samples += 1
        candidate = current
        return current.samples >= 4 && time - current.firstSeen >= 0.75
    }
}

private enum ReceiptScanImage {
    static let maximumJPEGSize = 4 * 1024 * 1024

    static func encode(_ photo: CIImage) throws -> Data {
        let context = CIContext(options: [.cacheIntermediates: false])
        let jpeg = try makeJPEG(photo, context: context)
        let codes = try decodeQR(in: jpeg)
        try Task.checkCancellation()

        // Keep the whole frame if we can't find the document or the crop loses a code.
        if let cropped = documentCrop(photo),
           let croppedJPEG = try? makeJPEG(cropped, context: context),
           let croppedCodes = try? decodeQR(in: croppedJPEG),
           Set(codes).isSubset(of: Set(croppedCodes))
        {
            return envelope(jpeg: croppedJPEG, codes: croppedCodes)
        }
        return envelope(jpeg: jpeg, codes: codes)
    }

    private static func documentCrop(_ image: CIImage) -> CIImage? {
        let request = VNDetectDocumentSegmentationRequest()
        let handler = VNImageRequestHandler(ciImage: image, options: [:])
        guard (try? handler.perform([request])) != nil, let document = request.results?.first else { return nil }
        let bounds = document.boundingBox
        guard bounds.width * bounds.height >= 0.15 else { return nil }

        let extent = image.extent
        func pixelPoint(_ corner: CGPoint) -> CGPoint {
            // Keep a margin around the detected paper so edge content survives.
            let x = min(1, max(0, bounds.midX + (corner.x - bounds.midX) * 1.06))
            let y = min(1, max(0, bounds.midY + (corner.y - bounds.midY) * 1.06))
            return CGPoint(x: extent.minX + x * extent.width, y: extent.minY + y * extent.height)
        }
        let filter = CIFilter.perspectiveCorrection()
        filter.inputImage = image
        filter.topLeft = pixelPoint(document.topLeft)
        filter.topRight = pixelPoint(document.topRight)
        filter.bottomLeft = pixelPoint(document.bottomLeft)
        filter.bottomRight = pixelPoint(document.bottomRight)
        return filter.outputImage
    }

    private static func makeJPEG(_ image: CIImage, context: CIContext) throws -> Data {
        let longestSide = max(image.extent.width, image.extent.height)
        guard longestSide.isFinite, longestSide > 0,
              let colorSpace = CGColorSpace(name: CGColorSpace.sRGB)
        else { throw PluginError.native }

        let attempts: [(CGFloat, Double)] = [(3200, 0.90), (2600, 0.77), (1800, 0.68)]
        for (maximumSide, quality) in attempts {
            try Task.checkCancellation()
            let scale = min(1, maximumSide / longestSide)
            let sized = image.transformed(by: CGAffineTransform(scaleX: scale, y: scale))
            let bytes = NSMutableData()
            guard
                let pixels = context.createCGImage(
                    sized, from: sized.extent, format: .RGBA8, colorSpace: colorSpace
                ),
                let output = CGImageDestinationCreateWithData(bytes, UTType.jpeg.identifier as CFString, 1, nil)
            else { throw PluginError.native }
            CGImageDestinationAddImage(
                output, pixels, [kCGImageDestinationLossyCompressionQuality: quality] as CFDictionary
            )
            guard CGImageDestinationFinalize(output), bytes.length > 0 else { throw PluginError.native }
            if bytes.length <= maximumJPEGSize {
                return bytes as Data
            }
        }
        throw PluginError.tooLarge
    }

    private static func decodeQR(in jpeg: Data) throws -> [Data] {
        let request = VNDetectBarcodesRequest()
        request.symbologies = [.qr]
        try VNImageRequestHandler(data: jpeg, options: [:]).perform([request])
        return request.results?.compactMap { observation in
            observation.payloadStringValue.map { Data($0.utf8) }
        } ?? []
    }

    /// Match the Android reply: LE u32 JPEG length, JPEG, u8 QR count, then LE u16 length and UTF-8 per QR.
    private static func envelope(jpeg: Data, codes: [Data]) -> Data {
        var seen = Set<Data>()
        var payloads: [Data] = []
        for code in codes where (1 ... 2048).contains(code.count) && seen.insert(code).inserted {
            payloads.append(code)
            if payloads.count == 4 {
                break
            }
        }
        var result = Data()
        result.reserveCapacity(5 + jpeg.count + payloads.reduce(0) { $0 + 2 + $1.count })
        func appendLength<T: FixedWidthInteger>(_ length: T) {
            withUnsafeBytes(of: length.littleEndian) { result.append(contentsOf: $0) }
        }
        appendLength(UInt32(jpeg.count))
        result.append(jpeg)
        result.append(UInt8(payloads.count))
        for payload in payloads {
            appendLength(UInt16(payload.count))
            result.append(payload)
        }
        return result
    }
}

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
