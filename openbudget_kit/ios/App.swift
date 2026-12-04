import AVFoundation
import CoreImage
import CoreImage.CIFilterBuiltins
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

@MainActor
private final class ReceiptCameraPlugin: NSObject, NativePlugin {
    let name = "receipt-camera"
    let methods: [UInt32] = [0, 1]
    private let context: NativePluginContext
    private var closed = false
    private var busy = false
    private var chooser: UIViewController?
    private var selection: CheckedContinuation<Data, Error>?

    init(context: NativePluginContext) {
        self.context = context
    }

    func invoke(method: UInt32, payload: NativeBuffer) async throws -> Data {
        guard methods.contains(method), payload.count == 0 else { throw PluginError.invalidArgument }
        guard !closed else { throw PluginError.cancelled }
        guard !busy else { throw PluginError.busy }
        let live = method == 1
        if live {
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
        if live {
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
        return result
    }

    func close() {
        closed = true
        finish(.failure(PluginError.cancelled))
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

@MainActor
private final class LiveReceiptCameraController: UIViewController, DataScannerViewControllerDelegate {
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
    private let shutter = UIButton(type: .system)
    private let qrOutline = CAShapeLayer()
    private var capture: Task<Void, Never>?
    private var stopped = false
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

        qrOutline.fillColor = UIColor.clear.cgColor
        qrOutline.strokeColor = UIColor.systemMint.cgColor
        qrOutline.lineWidth = 3
        qrOutline.lineJoin = .round
        qrOutline.shadowColor = UIColor.black.cgColor
        qrOutline.shadowOpacity = 0.8
        qrOutline.shadowRadius = 2
        qrOutline.shadowOffset = .zero
        scanner.overlayContainerView.layer.addSublayer(qrOutline)

        let close = UIButton(type: .system)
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

        status.text = "Hold the whole document in view"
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

        let controls = UIStackView(arrangedSubviews: [status, shutter])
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
    }

    override func viewDidLayoutSubviews() {
        super.viewDidLayoutSubviews()
        qrOutline.frame = scanner.overlayContainerView.bounds
    }

    override func viewDidAppear(_ animated: Bool) {
        super.viewDidAppear(animated)
        guard !stopped, capture == nil, !scanner.isScanning else { return }
        do {
            try scanner.startScanning()
            shutter.isEnabled = true
        } catch {
            complete(self, .failure(cameraError(for: error)))
        }
    }

    func stop() {
        stopped = true
        capture?.cancel()
        capture = nil
        scanner.delegate = nil
        scanner.stopScanning()
    }

    private func takePhoto() {
        guard !stopped, capture == nil, scanner.isScanning else { return }
        shutter.isEnabled = false
        status.text = "Preparing photo…"
        qrOutline.path = nil
        capture = Task { [weak self, scanner] in
            do {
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
                if let self {
                    self.complete(self, .success(bytes))
                }
            } catch {
                guard !Task.isCancelled, let self else { return }
                self.complete(self, .failure(self.cameraError(for: error)))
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
        guard !stopped else { return }
        complete(self, .failure(cameraError(for: error)))
    }

    func dataScanner(_: DataScannerViewController, didAdd _: [RecognizedItem], allItems: [RecognizedItem]) {
        updateFeedback(allItems)
    }

    func dataScanner(_: DataScannerViewController, didUpdate _: [RecognizedItem], allItems: [RecognizedItem]) {
        updateFeedback(allItems)
    }

    func dataScanner(_: DataScannerViewController, didRemove _: [RecognizedItem], allItems: [RecognizedItem]) {
        updateFeedback(allItems)
    }

    private func updateFeedback(_ items: [RecognizedItem]) {
        guard !stopped, capture == nil else { return }
        let path = CGMutablePath()
        var hasText = false
        for item in items {
            switch item {
            case let .barcode(barcode):
                let bounds = barcode.bounds
                path.addLines(between: [bounds.topLeft, bounds.topRight, bounds.bottomRight, bounds.bottomLeft])
                path.closeSubpath()
            case .text:
                hasText = true
            @unknown default:
                break
            }
        }
        qrOutline.path = path
        let hint =
            if !path.isEmpty {
                "QR code detected"
            } else if hasText {
                "Document text in view"
            } else {
                "Hold the whole document in view"
            }
        if status.text != hint {
            status.text = hint
        }
        if !path.isEmpty, !announcedQR, UIAccessibility.isVoiceOverRunning {
            announcedQR = true
            UIAccessibility.post(notification: .announcement, argument: hint)
        }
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
