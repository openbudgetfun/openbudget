// swift-tools-version:6.0
import PackageDescription

// RevenueCat's SDK through its Swift Package Manager mirror, which carries
// only the library. Pin the release you have tested on a device before a
// store submission; see the crate's readme.
let package = Package(
    name: "OpenBudgetPurchases",
    platforms: [.iOS(.v17)],
    products: [.library(name: "OpenBudgetPurchases", targets: ["OpenBudgetPurchases"])],
    dependencies: [
        .package(path: "../leptoskit_bridge_ffi"),
        .package(url: "https://github.com/RevenueCat/purchases-ios-spm.git", from: "5.0.0"),
    ],
    targets: [
        .target(
            name: "OpenBudgetPurchases",
            dependencies: [
                .product(name: "LeptosKitBridge", package: "leptoskit_bridge_ffi"),
                .product(name: "RevenueCat", package: "purchases-ios-spm"),
            ],
            path: "apple"
        ),
    ]
)
