package com.openbudget.app

import android.animation.ValueAnimator
import android.annotation.SuppressLint
import android.app.Activity
import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.drawable.Animatable
import android.graphics.drawable.Animatable2
import android.graphics.drawable.ColorDrawable
import android.graphics.drawable.Drawable
import android.os.Build
import android.os.SystemClock
import android.view.Choreographer
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.ViewTreeObserver
import android.view.WindowInsetsController
import android.view.animation.PathInterpolator
import android.widget.FrameLayout
import android.widget.ImageView
import dev.leptoskit.bridge.NativePlugin
import dev.leptoskit.bridge.PluginException
import java.nio.ByteBuffer
import kotlin.math.hypot
import kotlin.math.max

/**
 * Nest's arrival, over the app while it starts.
 *
 * The system's launch screen is the resting mark on the same ground, so the
 * first frame here continues it. From Android 12 the system hands that screen
 * to the main thread before it goes, so nothing here moves or loads until it
 * has: a busy main thread would leave the still picture on top. Then Nest
 * wakes, tosses the coin, catches it and the name appears. The render thread
 * plays both drawables, so they stay smooth while the main thread loads the
 * app underneath. The overlay leaves once the guest has a screen to show and
 * the mark is complete, or after [PATIENCE_MS] when the guest never answers.
 *
 * The artwork and its timing come from tools/brand/splash.cjs.
 */
@SuppressLint("ViewConstructor")
internal class SplashOverlay private constructor(
    private val activity: Activity,
    /** The whole animation plays once per process. Later starts only cover the load. */
    private val first: Boolean,
    /** The system's launch screen is over this one and has to go first. */
    private val covered: Boolean,
    private val startApp: (SplashOverlay) -> View?,
) : FrameLayout(activity) {
    private val animated = first && ValueAnimator.areAnimatorsEnabled()
    private val density = resources.displayMetrics.density
    private val ground = SplashGround(activity)
    private val nest = artwork(R.drawable.splash_nest, NEST_BELOW_CENTER_DP)
    private val word =
        artwork(if (animated) R.drawable.splash_word else R.drawable.splash_word_still, WORD_BELOW_CENTER_DP)
    private val bars = SplashBars(activity)
    private val firstFrame =
        ViewTreeObserver.OnPreDrawListener {
            if (begun && !appStarted) {
                appStarted = true
                // Behind the frame about to be drawn: creating the app blocks
                // this thread, and Nest is already moving by then.
                post { if (isAttachedToWindow) app = startApp(this) }
            }
            true
        }

    /**
     * Runs ahead of layout in every frame. Layout is what sends the bars' look
     * to the system, so whatever the app asked for since the last frame is put
     * back before anyone sees it.
     */
    private val holdBars =
        object : Runnable {
            override fun run() {
                if (barsReleased || !isAttachedToWindow) return
                bars.hold()
                postOnAnimation(this)
            }
        }

    /** The app's view, which paints its page colour as its background. */
    private var app: View? = null
    private var begun = false
    private var startedAt = 0L

    /** The name has landed: the artwork has nothing left to draw. */
    private var complete = !animated
    private var appStarted = false
    private var appReady = false
    private var leaving = false
    private var barsReleased = false

    init {
        importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS
        isClickable = true
        // The closing disc is larger than the window.
        clipChildren = false
        addView(ground, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT))
        if (first) ground.addView(word)
        addView(nest)
    }

    private fun artwork(
        drawable: Int,
        belowCenterDp: Float,
    ) = ImageView(activity).apply {
        setImageResource(drawable)
        translationY = belowCenterDp * density
        layoutParams = LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT, Gravity.CENTER)
    }

    override fun onAttachedToWindow() {
        super.onAttachedToWindow()
        viewTreeObserver.addOnPreDrawListener(firstFrame)
        holdBars.run()
        if (covered) postDelayed(::begin, HANDOVER_MS) else begin()
        postDelayed(::leave, PATIENCE_MS)
    }

    /** Nothing covers the overlay any more: Nest wakes and the app starts behind the next frame. */
    private fun begin() {
        if (begun || !isAttachedToWindow) return
        begun = true
        startedAt = SystemClock.uptimeMillis()
        if (animated) {
            (nest.drawable as Animatable).start()
            (word.drawable as Animatable2).apply {
                registerAnimationCallback(
                    object : Animatable2.AnimationCallback() {
                        override fun onAnimationEnd(drawable: Drawable) {
                            complete = true
                        }
                    },
                )
                start()
            }
        }
        invalidate()
    }

    override fun onDetachedFromWindow() {
        viewTreeObserver.removeOnPreDrawListener(firstFrame)
        removeCallbacks(holdBars)
        super.onDetachedFromWindow()
    }

    /**
     * The guest's first screen is on its way. Nest finishes, and the main
     * thread builds that screen: nothing can close smoothly until it has.
     */
    private fun ready() {
        if (appReady) return
        appReady = true
        val limit = max(startedAt + COMPLETE_MS, SystemClock.uptimeMillis()) + SETTLE_MS
        val frames = Choreographer.getInstance()
        frames.postFrameCallback(
            object : Choreographer.FrameCallback {
                private var last = 0L
                private var steady = 0

                override fun doFrame(at: Long) {
                    steady = if (last != 0L && at - last < STEADY_NS) steady + 1 else 0
                    last = at
                    val settled = complete && steady >= STEADY_FRAMES
                    if (settled || SystemClock.uptimeMillis() >= limit) {
                        drawApp()
                    } else if (!leaving) {
                        frames.postFrameCallback(this)
                    }
                }
            },
        )
    }

    /**
     * Android compiles a shader the first time it needs one, and that can take
     * longer than the whole closing. It also draws nothing that an opaque
     * colour covers completely, so the app has not been drawn at all yet. Both
     * happen here, behind a mark that has come to rest: once the ground is a
     * disc, everything the closing needs is in this one frame.
     */
    private fun drawApp() {
        if (leaving) return
        if (!ValueAnimator.areAnimatorsEnabled()) return leave()
        ground.round(width / 2f, middle())
        afterNextFrame(::leave)
        postDelayed(::leave, SETTLE_MS)
    }

    /** Where Nest is, who rises a little for the name. */
    private fun middle() = height / 2f - if (animated) NEST_RISE_DP * density else 0f

    /** The ground shrinks behind Nest, who is left on the app for a moment and then gone. */
    private fun leave() {
        if (leaving || !isAttachedToWindow) return
        leaving = true
        isClickable = false
        if (!ValueAnimator.areAnimatorsEnabled()) return remove()
        postDelayed(::releaseBars, UNCOVERED_MS)

        ground.round(width / 2f, middle())
        ground
            .animate()
            .scaleX(0f)
            .scaleY(0f)
            .setDuration(CLOSE_MS)
            .setInterpolator(PathInterpolator(0.6f, 0f, 0.3f, 1f))
        nest.pivotX = nest.width / 2f
        nest.pivotY = middle() - nest.top - nest.translationY
        nest
            .animate()
            .scaleX(NEST_SWELL)
            .scaleY(NEST_SWELL)
            .setDuration(SWELL_MS)
            .withEndAction {
                nest
                    .animate()
                    .scaleX(0f)
                    .scaleY(0f)
                    .setDuration(VANISH_MS)
                    .setInterpolator(PathInterpolator(0.6f, 0f, 0.9f, 0.5f))
                    .withEndAction(::remove)
            }
    }

    private fun releaseBars() {
        if (barsReleased) return
        barsReleased = true
        removeCallbacks(holdBars)
        bars.release((app?.background as? ColorDrawable)?.color)
    }

    private fun remove() {
        (nest.drawable as? Animatable)?.stop()
        (word.drawable as? Animatable)?.stop()
        // The parent may be laying out or drawing.
        post {
            val window = parent as? ViewGroup ?: return@post
            // The system changes its icons sooner than the app draws, so with
            // animations off they would go dark while the ground is still up.
            window.afterNextFrame(::releaseBars)
            window.removeView(this)
        }
    }

    /** What the guest calls, once, when a real screen has replaced its loading one. */
    private inner class ReadyPlugin : NativePlugin {
        override val name = "splash"
        override val methods = intArrayOf(0)

        override suspend fun invoke(
            method: Int,
            payload: ByteBuffer,
        ): ByteArray {
            if (method != 0 || payload.hasRemaining()) throw PluginException(PluginException.INVALID_ARGUMENT)
            ready()
            return ByteArray(0)
        }
    }

    fun plugin(): NativePlugin = ReadyPlugin()

    companion object {
        // Where the drawables' boxes sit against the mark's centre, and how far
        // Nest rises for the name. See BOARD in tools/brand/splash.cjs.
        private const val NEST_BELOW_CENTER_DP = -52.8f
        private const val WORD_BELOW_CENTER_DP = 148.8f
        private const val NEST_RISE_DP = 23.04f

        private const val COMPLETE_MS = 1040L

        /** Frames this close together, this many in a row, mean the first draws are over. */
        private const val STEADY_NS = 40_000_000L
        private const val STEADY_FRAMES = 3

        /** How long to wait for either on a phone that never gets there. */
        private const val SETTLE_MS = 1_000L
        private const val PATIENCE_MS = 8_000L

        /** How long to wait for the system's launch screen when it never says it has gone. */
        private const val HANDOVER_MS = 700L
        private const val CLOSE_MS = 320L

        /** When the closing circle reaches the status bar. */
        private const val UNCOVERED_MS = 100L
        private const val SWELL_MS = 190L
        private const val VANISH_MS = 190L
        private const val NEST_SWELL = 1.07f

        private var played = false

        /**
         * Covers the whole window, bars included, until the app is ready.
         * [startApp] creates the app and puts it under the overlay. An activity
         * [recreated] in a running process, as after a rotation, has no launch
         * screen from the system.
         */
        fun show(
            activity: Activity,
            recreated: Boolean,
            startApp: (SplashOverlay) -> View?,
        ) {
            val handsOver = Build.VERSION.SDK_INT >= Build.VERSION_CODES.S
            val overlay =
                SplashOverlay(
                    activity,
                    first = !played,
                    covered = handsOver && !(played && recreated),
                    startApp,
                )
            played = true
            (activity.window.decorView as ViewGroup).addView(
                overlay,
                LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT),
            )
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                // The same picture is already underneath. The system's own fade
                // would show it twice.
                activity.splashScreen.setOnExitAnimationListener {
                    it.remove()
                    overlay.begin()
                }
            }
        }
    }
}

/**
 * The splash's plum: flat while Nest performs, then a disc that closes by
 * scaling. A clip would do the same, but Android draws a clipped colour and a
 * clipped name with shaders of their own.
 */
private class SplashGround(
    context: Context,
) : FrameLayout(context) {
    private val plum = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = context.getColor(R.color.openbudget_splash) }
    private var reach = 0f

    init {
        setBackgroundColor(plum.color)
    }

    /** Becomes a disc about this point that still covers the whole window. */
    fun round(
        x: Float,
        y: Float,
    ) {
        pivotX = x
        pivotY = y
        reach = hypot(max(x, width - x), max(y, height - y)) + SOFT_EDGE_PX
        setBackgroundColor(Color.TRANSPARENT)
        invalidate()
    }

    override fun onDraw(canvas: Canvas) {
        if (reach > 0f) canvas.drawCircle(pivotX, pivotY, reach, plum)
    }

    private companion object {
        const val SOFT_EDGE_PX = 2f
    }
}

/** Runs [action] once the next frame is on the screen or, before Android 10, on its way there. */
private fun View.afterNextFrame(action: () -> Unit) {
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
        viewTreeObserver.registerFrameCommitCallback(action)
    } else {
        postOnAnimation { post(action) }
    }
}

/**
 * Keeps the system bars on the splash's ground. The app paints them for its
 * own screen as soon as it draws, which is while the splash still covers it,
 * so they are handed over when the splash leaves.
 */
@Suppress("DEPRECATION")
private class SplashBars(
    activity: Activity,
) {
    private val window = activity.window
    private val ground = activity.getColor(R.color.openbudget_splash)

    // Android 15 draws edge to edge and ignores both colours.
    private val coloured = Build.VERSION.SDK_INT < Build.VERSION_CODES.VANILLA_ICE_CREAM
    private var status = window.statusBarColor
    private var navigation = window.navigationBarColor

    fun hold() {
        if (coloured && window.statusBarColor != ground) {
            status = window.statusBarColor
            window.statusBarColor = ground
        }
        if (coloured && window.navigationBarColor != ground) {
            navigation = window.navigationBarColor
            window.navigationBarColor = ground
        }
        if (hasDarkIcons()) useDarkIcons(false)
    }

    /** [canvas] is the colour the app paints behind the bars, when it has one. */
    fun release(canvas: Int?) {
        if (coloured) {
            window.statusBarColor = status
            window.navigationBarColor = navigation
        }
        useDarkIcons(canvas == null || Color.luminance(canvas) > LIGHT_LUMINANCE)
    }

    private fun hasDarkIcons(): Boolean =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            (window.insetsController?.systemBarsAppearance ?: 0) and LIGHT_BARS != 0
        } else {
            window.decorView.systemUiVisibility and LIGHT_FLAGS != 0
        }

    private fun useDarkIcons(dark: Boolean) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            window.insetsController?.setSystemBarsAppearance(if (dark) LIGHT_BARS else 0, LIGHT_BARS)
        } else {
            val others = window.decorView.systemUiVisibility and LIGHT_FLAGS.inv()
            window.decorView.systemUiVisibility = if (dark) others or LIGHT_FLAGS else others
        }
    }

    private companion object {
        const val LIGHT_BARS =
            WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS or
                WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS
        const val LIGHT_FLAGS = View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR or View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR

        /** The point LeptosKit itself switches the icons at. */
        const val LIGHT_LUMINANCE = 0.5f
    }
}
