package com.openbudget.app

import android.app.Activity
import android.content.Intent
import android.content.res.Configuration
import android.graphics.drawable.ColorDrawable
import android.os.Build
import android.os.Bundle
import android.view.ViewTreeObserver
import android.view.WindowInsets
import android.window.OnBackInvokedDispatcher
import androidx.browser.customtabs.CustomTabsClient
import dev.leptoskit.bridge.NativeActivityResult
import dev.leptoskit.bridge.NativeActivityResultBroker
import dev.leptoskit.bridge.NativeActivityResultHost
import dev.leptoskit.bridge.NativePermissionBroker
import dev.leptoskit.bridge.NativePermissionHost
import dev.leptoskit.bridge.NativePlugin
import dev.leptoskit.bridge.PluginException
import dev.leptoskit.mobile.GeneratedPlugins
import dev.leptoskit.mobile.LeptosKitApplicationView
import java.nio.ByteBuffer

class MainActivity :
    Activity(),
    NativePermissionHost,
    NativeActivityResultHost {
    private var content: LeptosKitApplicationView? = null
    private val requests = NativeRequests(this)

    override suspend fun requestNativePermissions(permissions: Array<String>): IntArray = requests.permissions.request(permissions)

    override suspend fun launchPluginActivity(intent: Intent): NativeActivityResult = requests.activityResults.launch(intent)

    @Deprecated("Android platform callback; delegated to the owned activity-result broker")
    override fun onActivityResult(
        requestCode: Int,
        resultCode: Int,
        data: Intent?,
    ) {
        super.onActivityResult(requestCode, resultCode, data)
        requests.activityResults.onResult(requestCode, resultCode, data)
    }

    override fun onRequestPermissionsResult(
        requestCode: Int,
        permissions: Array<out String>,
        grantResults: IntArray,
    ) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        requests.permissions.onResult(requestCode, permissions, grantResults)
    }

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        requests.restoreState(state)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            // The view paints the page's own ground behind the bars and picks
            // contrasting bar icons for it; the system's three-button scrim
            // would lay a light strip over a dark page.
            window.isNavigationBarContrastEnforced = false
        }
        paintWindowGround()
        SplashOverlay.show(this, recreated = state != null) { splash ->
            if (isDestroyed) return@show null
            applicationView(this, splash).also { view ->
                content = view
                setContentView(view)
                startInSystemAppearance(view)
            }
        }
        noteAppShortcutLaunch(intent)
        noteDeepLink(intent)
        // A recreated activity (rotation, process restore) holds the intent
        // that started it; that link was already followed.
        if (state == null) DeepLinkPlugin.note(intent)

        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            // Android 13 and later deliver Back only here: the manifest opts in
            // with enableOnBackInvokedCallback, and Android 16 requires it.
            onBackInvokedDispatcher.registerOnBackInvokedCallback(OnBackInvokedDispatcher.PRIORITY_DEFAULT) {
                if (!putKeyboardAway()) offerSystemBack()
            }
        }
    }

    /**
     * Back puts a showing keyboard away before it closes anything. Android 16
     * gives that Back to the keyboard itself, but Android 14 hands it to this
     * callback with the keyboard still up, so without this one Back closed the
     * sheet under the field and left the keyboard over the next screen. True
     * when the keyboard was showing and this Back was spent putting it away.
     */
    private fun putKeyboardAway(): Boolean {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R) return false
        val insets = window.decorView.rootWindowInsets ?: return false
        if (!insets.isVisible(WindowInsets.Type.ime())) return false

        window.insetsController?.hide(WindowInsets.Type.ime())
        return true
    }

    /**
     * The guest starts light: the generated host's start call carries no
     * appearance, and only a later resize does. When the system is dark at
     * launch, hand the view its configuration again once it has laid out and
     * started the guest, which resizes it with the dark flag, so the first
     * screen is drawn in the system's appearance. A later switch reaches the
     * view as a configuration change, which the manifest keeps in this
     * activity (`uiMode` in `configChanges`) rather than recreating it.
     */
    private fun startInSystemAppearance(view: LeptosKitApplicationView) {
        val night = resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK
        if (night != Configuration.UI_MODE_NIGHT_YES) return

        view.viewTreeObserver.addOnGlobalLayoutListener(
            object : ViewTreeObserver.OnGlobalLayoutListener {
                override fun onGlobalLayout() {
                    if (view.width <= 0 || view.height <= 0) return
                    view.viewTreeObserver.removeOnGlobalLayoutListener(this)
                    // Posted behind the start the guest view queued while laying out.
                    view.post { view.dispatchConfigurationChanged(resources.configuration) }
                }
            },
        )
    }

    override fun onConfigurationChanged(configuration: Configuration) {
        super.onConfigurationChanged(configuration)
        paintWindowGround()
    }

    /**
     * Paints the window and the system bars in the app's ground for the
     * current appearance. The bars are drawn in the window's bar colours,
     * which the theme sets for the launch screen; the activity outlives a
     * light or dark switch, so without this they would keep those.
     */
    private fun paintWindowGround() {
        val ground = getColor(R.color.openbudget_ground)
        window.setBackgroundDrawable(ColorDrawable(ground))
        @Suppress("DEPRECATION")
        window.statusBarColor = ground
        @Suppress("DEPRECATION")
        window.navigationBarColor = ground
    }

    @Deprecated("Android 12 and earlier deliver Back here; later versions use the callback registered in onCreate")
    override fun onBackPressed() = offerSystemBack()

    /**
     * Offers Back to the app's file router first, and leaves only when it has
     * nothing to go back to. The router answers from the guest thread, a moment
     * later. Only it knows whether it can go back, so the Back callback stays
     * registered and Android never previews going home; a Back that arrives
     * while the router is still answering the last one waits its turn.
     */
    private fun offerSystemBack() {
        val view = content ?: return leave()

        view.offerSystemBack { wentBack -> if (!wentBack) leave() }
    }

    /** Does what Back does when nothing handles it: finishes, or moves a root task to the back. */
    private fun leave() {
        if (isFinishing || isDestroyed) return

        @Suppress("DEPRECATION")
        super.onBackPressed()
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        noteAppShortcutLaunch(intent)
        noteDeepLink(intent)
        DeepLinkPlugin.note(intent)
    }

    override fun onSaveInstanceState(state: Bundle) {
        requests.saveState(state)
        super.onSaveInstanceState(state)
    }

    override fun onResume() {
        super.onResume()
        requests.setActive(true)
    }

    override fun onPause() {
        requests.setActive(false)
        super.onPause()
    }

    override fun onDestroy() {
        requests.close()
        content?.close()
        content = null
        super.onDestroy()
    }
}

private class NativeRequests(
    private val activity: Activity,
) {
    val permissions by lazy { NativePermissionBroker(activity) }
    val activityResults by lazy { NativeActivityResultBroker(activity) }

    fun restoreState(state: Bundle?) {
        permissions.restoreState(state)
        activityResults.restoreState(state)
    }

    fun saveState(state: Bundle) {
        permissions.saveState(state)
        activityResults.saveState(state)
    }

    fun setActive(active: Boolean) {
        permissions.setActive(active)
        activityResults.setActive(active)
    }

    fun close() {
        permissions.close()
        activityResults.close()
    }
}

private fun applicationView(
    activity: MainActivity,
    splash: SplashOverlay,
): LeptosKitApplicationView {
    val embedded = activity.assets.open("app.lkb").use { it.readBytes() }
    val configuration = activity.assets.open("codepush.json").use { it.readBytes() }

    return LeptosKitApplicationView(activity, embedded, configuration) { bridge, dispatcher ->
        GeneratedPlugins.register(activity, bridge, dispatcher)
        dispatcher.register(bridge, AuthTabSupport(activity))
        dispatcher.register(bridge, DeepLinkPlugin())
        dispatcher.register(bridge, splash.plugin())
        dispatcher.register(bridge, ReceiptCameraPlugin(activity, activity, activity))
        dispatcher.register(bridge, ReceiptFilePlugin(activity, activity))
    }
}

// The SDK checks Auth Tab support only on launch. Check the same browser
// before offering provider sign-in, without opening an authorization page.
private class AuthTabSupport(
    private val activity: Activity,
) : NativePlugin {
    override val name = "auth-tab-support"
    override val methods = intArrayOf(0)

    override suspend fun invoke(
        method: Int,
        payload: ByteBuffer,
    ): ByteArray {
        if (method != 0 || payload.hasRemaining()) throw PluginException(PluginException.INVALID_ARGUMENT)
        val browser = CustomTabsClient.getPackageName(activity, null)
        val supported = browser != null && CustomTabsClient.isAuthTabSupported(activity, browser)
        return if (supported) byteArrayOf(1) else byteArrayOf(0)
    }
}

private fun noteAppShortcutLaunch(intent: Intent?) {
    // Soft-resolve so apps that omit `app-shortcuts` still compile.
    try {
        val plugin =
            Class.forName("dev.leptoskit.plugins.appshortcuts.AppShortcutsPlugin")
        plugin.getMethod("noteLaunchIfPresent", Intent::class.java).invoke(null, intent)
    } catch (_: ClassNotFoundException) {
    } catch (_: ReflectiveOperationException) {
    }
}

/** Pushes an inbound VIEW intent into the deep-link plugin when registered. */
private fun noteDeepLink(intent: Intent?) {
    if (intent == null) {
        return
    }
    try {
        val plugin = Class.forName("dev.leptoskit.plugins.deeplink.DeepLinkPlugin")
        plugin.getMethod("noteIntentIfPresent", Intent::class.java).invoke(null, intent)
    } catch (_: ClassNotFoundException) {
    } catch (_: ReflectiveOperationException) {
    }
}
