package com.openbudget.app

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.ImageFormat
import android.graphics.Matrix
import android.graphics.Paint
import androidx.camera.core.ImageProxy
import java.io.ByteArrayOutputStream
import java.io.OutputStream
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.roundToInt

internal fun ImageProxy.scanLuma(maxEdge: Int): ScanLuma {
    val plane = planes[0]
    val buffer = plane.buffer
    val crop = cropRect
    val rotation = imageInfo.rotationDegrees
    val rawWidth = crop.width()
    val rawHeight = crop.height()
    val (width, height) = fitWithin(rawWidth, rawHeight, maxEdge)
    val sideways = rotation == 90 || rotation == 270
    val uprightWidth = if (sideways) height else width
    val uprightHeight = if (sideways) width else height
    val pixels = ByteArray(width * height)
    val origin = buffer.position() + crop.top * plane.rowStride + crop.left * plane.pixelStride
    for (y in 0 until height) {
        val row = origin + (y * rawHeight / height) * plane.rowStride
        for (x in 0 until width) {
            val index =
                when (rotation) {
                    90 -> x * uprightWidth + height - 1 - y
                    180 -> (height - 1 - y) * width + width - 1 - x
                    270 -> (width - 1 - x) * uprightWidth + y
                    else -> y * width + x
                }
            pixels[index] = buffer.get(row + (x * rawWidth / width) * plane.pixelStride)
        }
    }
    return ScanLuma(pixels, uprightWidth, uprightHeight)
}

internal fun ScanLuma.shrink(maxEdge: Int): ScanLuma {
    val (outWidth, outHeight) = fitWithin(width, height, maxEdge)
    if (width == outWidth && height == outHeight) return this
    val downsampled = ByteArray(outWidth * outHeight)
    for (y in 0 until outHeight) {
        for (x in 0 until outWidth) {
            downsampled[y * outWidth + x] = pixels[(y * height / outHeight) * width + x * width / outWidth]
        }
    }
    return ScanLuma(downsampled, outWidth, outHeight)
}

internal sealed interface ReceiptCapture {
    data class Ready(
        val scan: ReceiptScanResult,
    ) : ReceiptCapture

    data object TryAgain : ReceiptCapture

    data object TooLarge : ReceiptCapture
}

internal class ReceiptScanImages(
    private val detector: ReceiptDocumentDetector,
) {
    fun capture(
        image: ImageProxy,
        automatic: Boolean,
    ): ReceiptCapture {
        if (image.format != ImageFormat.JPEG) return ReceiptCapture.TryAgain
        val rotation = image.imageInfo.rotationDegrees
        val buffer = image.planes[0].buffer
        if (buffer.remaining() !in 1..MAX_CAMERA_BYTES) return ReceiptCapture.TooLarge
        val raw = ByteArray(buffer.remaining()).also { buffer.get(it) }
        val options = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeByteArray(raw, 0, raw.size, options)
        val longSide = max(options.outWidth, options.outHeight)
        if (longSide <= 0) return ReceiptCapture.TryAgain
        options.inJustDecodeBounds = false
        options.inSampleSize = 1
        while (longSide / options.inSampleSize > MAX_BITMAP_EDGE) options.inSampleSize *= 2
        val decoded = BitmapFactory.decodeByteArray(raw, 0, raw.size, options) ?: return ReceiptCapture.TryAgain
        val upright =
            try {
                Bitmap.createBitmap(decoded, 0, 0, decoded.width, decoded.height, Matrix().apply { postRotate(rotation.toFloat()) }, true)
            } finally {
                if (rotation != 0) decoded.recycle()
            }
        try {
            val originalQr = ScanQr.decode(upright.luma(1600))
            val document = detector.detect(upright.luma(256), originalQr.mapNotNull { it.area })
            if (automatic && document?.readable != true) return ReceiptCapture.TryAgain
            val cropped = document?.takeIf { it.readable }?.let { upright.rectify(it.outline) }
            if (automatic && cropped == null) return ReceiptCapture.TryAgain
            val selected = cropped ?: upright
            try {
                val jpeg = selected.boundedJpeg() ?: return ReceiptCapture.TooLarge
                val qr = if (cropped == null) originalQr else ScanQr.decode(cropped.luma(1600))
                return ReceiptCapture.Ready(ReceiptScanResult(jpeg, qr.map { it.text }))
            } finally {
                cropped?.recycle()
            }
        } finally {
            upright.recycle()
        }
    }

    private companion object {
        const val MAX_CAMERA_BYTES = 24 * 1024 * 1024
        const val MAX_BITMAP_EDGE = 2800
    }
}

private fun fitWithin(
    width: Int,
    height: Int,
    maxEdge: Int,
): Pair<Int, Int> {
    val scale = (maxEdge.toFloat() / max(width, height)).coerceAtMost(1f)
    return (width * scale).roundToInt().coerceAtLeast(1) to (height * scale).roundToInt().coerceAtLeast(1)
}

private fun Bitmap.luma(maxEdge: Int): ScanLuma {
    val (outWidth, outHeight) = fitWithin(width, height, maxEdge)
    val scaled = Bitmap.createScaledBitmap(this, outWidth, outHeight, true)
    try {
        val pixels = ByteArray(outWidth * outHeight)
        val row = IntArray(outWidth)
        for (y in 0 until outHeight) {
            scaled.getPixels(row, 0, outWidth, 0, y, outWidth, 1)
            for (x in row.indices) {
                val rgb = row[x]
                val red = (rgb shr 16) and 255
                val green = (rgb shr 8) and 255
                val blue = rgb and 255
                pixels[y * outWidth + x] = ((306 * red + 601 * green + 117 * blue) shr 10).toByte()
            }
        }
        return ScanLuma(pixels, outWidth, outHeight)
    } finally {
        if (scaled !== this) scaled.recycle()
    }
}

private fun Bitmap.rectify(outline: DocumentOutline): Bitmap? {
    val corners = outline.corners.map { ScanPoint(it.x * width, it.y * height) }

    fun distance(
        first: Int,
        second: Int,
    ): Float = hypot(corners[first].x - corners[second].x, corners[first].y - corners[second].y)

    val outWidth = max(distance(0, 1), distance(3, 2)).roundToInt().coerceIn(1, width)
    val outHeight = max(distance(0, 3), distance(1, 2)).roundToInt().coerceIn(1, height)
    val source = corners.flatMap { listOf(it.x, it.y) }.toFloatArray()
    val target = floatArrayOf(0f, 0f, outWidth.toFloat(), 0f, outWidth.toFloat(), outHeight.toFloat(), 0f, outHeight.toFloat())
    val matrix = Matrix()
    if (!matrix.setPolyToPoly(source, 0, target, 0, 4)) return null
    return Bitmap.createBitmap(outWidth, outHeight, Bitmap.Config.ARGB_8888).also {
        Canvas(it).drawBitmap(this, matrix, Paint(Paint.FILTER_BITMAP_FLAG))
    }
}

private fun Bitmap.boundedJpeg(): ByteArray? {
    val output = CappedJpegStream()
    for (quality in listOf(92, 82, 70)) {
        if (!compress(Bitmap.CompressFormat.JPEG, quality, output)) return null
        output.result()?.let { return it }
        output.reset()
    }
    return null
}

private class CappedJpegStream : OutputStream() {
    private val bytes = ByteArrayOutputStream()
    private var overflowed = false

    override fun write(value: Int) {
        if (fits(1)) bytes.write(value)
    }

    override fun write(
        buffer: ByteArray,
        offset: Int,
        length: Int,
    ) {
        if (fits(length)) bytes.write(buffer, offset, length)
    }

    private fun fits(count: Int): Boolean {
        if (count > ReceiptScanResult.MAX_JPEG_BYTES - bytes.size()) overflowed = true
        return !overflowed
    }

    fun result(): ByteArray? = if (!overflowed && bytes.size() > 0) bytes.toByteArray() else null

    fun reset() {
        bytes.reset()
        overflowed = false
    }
}
