package com.openbudget.app

import android.content.Context
import android.content.res.ColorStateList
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.RippleDrawable
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.Button
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.TextView
import androidx.camera.view.PreviewView
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import kotlin.math.min
import kotlin.math.roundToInt

internal class ReceiptScanScreen(
    context: Context,
    close: () -> Unit,
    shutter: () -> Unit,
) : LinearLayout(context) {
    val preview =
        PreviewView(context).apply {
            scaleType = PreviewView.ScaleType.FIT_CENTER
            implementationMode = PreviewView.ImplementationMode.COMPATIBLE
            importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO
            setBackgroundColor(Color.BLACK)
        }

    private val guide = ScanGuide(context)
    private val status =
        label(16).apply {
            gravity = Gravity.CENTER
            accessibilityLiveRegion = ACCESSIBILITY_LIVE_REGION_POLITE
        }
    private val shutterButton =
        Button(context).apply {
            isAllCaps = false
            setText(R.string.receipt_scan_shutter)
            setTextColor(SCAN_GROUND)
            textSize = 16f
            background = ripple(Color.WHITE, 26)
            minHeight = dp(52)
            isEnabled = false
            alpha = 0.45f
            setOnClickListener { shutter() }
        }

    init {
        orientation = VERTICAL
        setBackgroundColor(SCAN_GROUND)
        setShowWhenStartingCamera()

        val header =
            LinearLayout(context).apply {
                gravity = Gravity.CENTER_VERTICAL
                setPadding(dp(16), dp(8), dp(16), dp(8))
                addView(
                    label(20).apply {
                        setText(R.string.receipt_scan_title)
                        accessibilityHeading()
                    },
                    LayoutParams(0, WRAP_CONTENT, 1f),
                )
                addView(
                    Button(context).apply {
                        setText(R.string.receipt_scan_close)
                        isAllCaps = false
                        textSize = 15f
                        setTextColor(Color.WHITE)
                        minHeight = dp(48)
                        background = ripple(0xFF263342.toInt(), 24)
                        setOnClickListener { close() }
                    },
                    LayoutParams(dp(88), WRAP_CONTENT),
                )
            }
        addView(header, LayoutParams(MATCH_PARENT, WRAP_CONTENT))

        val viewfinder =
            FrameLayout(context).apply {
                addView(preview, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT))
                addView(guide, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT))
            }
        addView(viewfinder, LayoutParams(MATCH_PARENT, 0, 1f))

        val footer =
            LinearLayout(context).apply {
                orientation = VERTICAL
                gravity = Gravity.CENTER
                setPadding(dp(16), dp(10), dp(16), dp(12))
                addView(status, LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { bottomMargin = dp(8) })
                addView(shutterButton, LayoutParams(dp(168), WRAP_CONTENT))
            }
        addView(footer, LayoutParams(MATCH_PARENT, WRAP_CONTENT))
        ViewCompat.setOnApplyWindowInsetsListener(this) { _, insets ->
            val edges = insets.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout())
            setPadding(edges.left, edges.top, edges.right, edges.bottom)
            insets
        }
    }

    fun setCameraReady() {
        shutterButton.isEnabled = true
        shutterButton.alpha = 1f
        showObservation(null, false)
    }

    fun setCapturing() {
        shutterButton.isEnabled = false
        status.setText(R.string.receipt_scan_capturing)
        guide.setCue(true)
    }

    fun showRetry() {
        shutterButton.isEnabled = true
        status.setText(R.string.receipt_scan_retry)
        guide.setCue(false)
    }

    fun showObservation(
        document: DocumentEvidence?,
        qr: Boolean,
    ) {
        val message =
            when {
                document?.readable == true && qr -> R.string.receipt_scan_document_qr
                document?.readable == true -> R.string.receipt_scan_hold
                qr -> R.string.receipt_scan_qr_found
                document != null -> R.string.receipt_scan_move_closer
                else -> R.string.receipt_scan_aim
            }
        val text = context.getText(message)
        if (status.text != text) status.text = text
        guide.setCue(qr || document?.readable == true)
    }

    private fun setShowWhenStartingCamera() = status.setText(R.string.receipt_scan_starting)

    private fun label(size: Int) =
        TextView(context).apply {
            textSize = size.toFloat()
            setTextColor(Color.WHITE)
        }

    private fun View.accessibilityHeading() = ViewCompat.setAccessibilityHeading(this, true)

    private fun ripple(
        color: Int,
        radius: Int,
    ): RippleDrawable =
        RippleDrawable(
            ColorStateList.valueOf(0x507B9BB7),
            GradientDrawable().apply {
                setColor(color)
                cornerRadius = dp(radius).toFloat()
            },
            null,
        )

    private fun dp(value: Int): Int = (value * resources.displayMetrics.density).roundToInt()

    private companion object {
        val SCAN_GROUND = 0xFF101821.toInt()
    }
}

private class ScanGuide(
    context: Context,
) : View(context) {
    private var found = false
    private val stroke =
        Paint(Paint.ANTI_ALIAS_FLAG).apply {
            strokeWidth = resources.displayMetrics.density * 2f
            strokeCap = Paint.Cap.ROUND
            setShadowLayer(strokeWidth * 2, 0f, 0f, Color.BLACK)
        }

    init {
        importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO
    }

    fun setCue(value: Boolean) {
        if (found == value) return
        found = value
        invalidate()
    }

    override fun onDraw(canvas: Canvas) {
        super.onDraw(canvas)
        val ratio = if (height >= width) 0.75f else 4f / 3f
        val frameWidth = min(width.toFloat(), height * ratio) * 0.88f
        val frameHeight = min(height.toFloat(), width / ratio) * 0.88f
        val left = (width - frameWidth) / 2
        val right = width - left
        val top = (height - frameHeight) / 2
        val bottom = height - top
        val arm = min(frameWidth, frameHeight) * 0.09f
        stroke.color = if (found) 0xFF91FFF1.toInt() else 0xCCFFFFFF.toInt()
        canvas.drawLines(
            floatArrayOf(
                left,
                top + arm,
                left,
                top,
                left,
                top,
                left + arm,
                top,
                right - arm,
                top,
                right,
                top,
                right,
                top,
                right,
                top + arm,
                right,
                bottom - arm,
                right,
                bottom,
                right,
                bottom,
                right - arm,
                bottom,
                left + arm,
                bottom,
                left,
                bottom,
                left,
                bottom,
                left,
                bottom - arm,
            ),
            stroke,
        )
    }
}
