package com.openbudget.app

import com.google.zxing.BinaryBitmap
import com.google.zxing.DecodeHintType
import com.google.zxing.PlanarYUVLuminanceSource
import com.google.zxing.ReaderException
import com.google.zxing.ResultPoint
import com.google.zxing.common.HybridBinarizer
import com.google.zxing.multi.qrcode.QRCodeMultiReader
import kotlin.math.hypot

internal data class ScanPoint(
    val x: Float,
    val y: Float,
)

internal data class DocumentOutline(
    val topLeft: ScanPoint,
    val topRight: ScanPoint,
    val bottomRight: ScanPoint,
    val bottomLeft: ScanPoint,
) {
    val corners: List<ScanPoint> get() = listOf(topLeft, topRight, bottomRight, bottomLeft)

    fun staysNear(other: DocumentOutline): Boolean = corners.zip(other.corners).all { (a, b) -> hypot(a.x - b.x, a.y - b.y) <= 0.035f }
}

internal data class DocumentEvidence(
    val outline: DocumentOutline,
    val readable: Boolean,
)

internal data class ScanLuma(
    val pixels: ByteArray,
    val width: Int,
    val height: Int,
) {
    operator fun get(
        x: Int,
        y: Int,
    ): Int = pixels[y * width + x].toInt() and 255
}

internal object ScanQr {
    data class Hit(
        val text: String,
        val area: ScanArea?,
    )

    fun decode(image: ScanLuma): List<Hit> {
        val source = PlanarYUVLuminanceSource(image.pixels, image.width, image.height, 0, 0, image.width, image.height, false)
        val reader = QRCodeMultiReader()
        val bitmap = BinaryBitmap(HybridBinarizer(source))
        val hints = mapOf(DecodeHintType.TRY_HARDER to true)
        val results =
            try {
                reader.decodeMultiple(bitmap, hints).toList()
            } catch (_: ReaderException) {
                emptyList()
            }
        if (results.isNotEmpty()) {
            return results.map { Hit(it.text, area(it.resultPoints, image.width, image.height)) }
        }
        return try {
            val result = reader.decode(bitmap, hints)
            listOf(Hit(result.text, area(result.resultPoints, image.width, image.height)))
        } catch (_: ReaderException) {
            emptyList()
        }
    }

    private fun area(
        points: Array<ResultPoint>?,
        width: Int,
        height: Int,
    ): ScanArea? {
        if (points == null || points.size < 3) return null
        // ZXing reports the lower-left, upper-left and upper-right finder centers.
        val (lowerLeft, upperLeft, upperRight) = points
        val xs = listOf(lowerLeft.x, upperLeft.x, upperRight.x, lowerLeft.x + upperRight.x - upperLeft.x)
        val ys = listOf(lowerLeft.y, upperLeft.y, upperRight.y, lowerLeft.y + upperRight.y - upperLeft.y)
        val padding = maxOf(xs.max() - xs.min(), ys.max() - ys.min()) * 0.26f
        return ScanArea(
            (xs.min() - padding) / width,
            (ys.min() - padding) / height,
            (xs.max() + padding) / width,
            (ys.max() + padding) / height,
        )
    }
}

internal data class ScanArea(
    val left: Float,
    val top: Float,
    val right: Float,
    val bottom: Float,
) {
    fun contains(
        x: Float,
        y: Float,
    ): Boolean = x in left..right && y in top..bottom
}

/**
 * Finds light paper against a darker surround. Four supported edges and sharp,
 * distributed ink are required before the outline can trigger the shutter.
 */
internal class ReceiptDocumentDetector {
    private val histogram = IntArray(256)
    private var visited = BooleanArray(0)
    private var queue = IntArray(0)

    fun detect(
        image: ScanLuma,
        qrAreas: List<ScanArea> = emptyList(),
    ): DocumentEvidence? {
        val size = image.width * image.height
        if (image.width < 32 || image.height < 32 || size > 256 * 256) return null
        histogram.fill(0)
        image.pixels.forEach { histogram[it.toInt() and 255]++ }
        val dark = percentile(size / 8)
        val light = percentile(size * 7 / 8)
        if (light - dark < 36 || light < 135) return null
        val threshold = (dark + light) / 2
        if (visited.size < size) {
            visited = BooleanArray(size)
            queue = IntArray(size)
        } else {
            visited.fill(false, 0, size)
        }

        var bestSize = size / 14
        var best: DocumentEvidence? = null
        for (index in 0 until size) {
            if (visited[index] || (image.pixels[index].toInt() and 255) < threshold) continue
            val component = flood(image, index, threshold, bestSize) ?: continue
            val corners = component.corners
            if (corners.indices.any { !supportedEdge(image, corners[it], corners[(it + 1).mod(4)], threshold) }) continue
            val outline = corners.map { ScanPoint(it.x / image.width.toFloat(), it.y / image.height.toFloat()) }
            best =
                DocumentEvidence(
                    DocumentOutline(outline[0], outline[1], outline[2], outline[3]),
                    hasInk(image, corners, threshold, qrAreas),
                )
            bestSize = component.count
        }
        return best
    }

    private fun percentile(target: Int): Int {
        var total = 0
        return histogram.indexOfFirst {
            total += it
            total >= target
        }
    }

    private data class Pixel(
        val x: Int,
        val y: Int,
    )

    private data class Component(
        val count: Int,
        val corners: List<Pixel>,
    )

    private fun flood(
        image: ScanLuma,
        start: Int,
        threshold: Int,
        minSize: Int,
    ): Component? {
        val width = image.width
        val height = image.height
        var head = 0
        var tail = 0
        var topLeft = start
        var topRight = start
        var bottomRight = start
        var bottomLeft = start
        var touchesBorder = false

        fun add(index: Int) {
            if (!visited[index] && (image.pixels[index].toInt() and 255) >= threshold) {
                visited[index] = true
                queue[tail++] = index
            }
        }
        add(start)
        while (head < tail) {
            val index = queue[head++]
            val x = index.mod(width)
            val y = index / width
            if (x + y < topLeft.mod(width) + topLeft / width) topLeft = index
            if (x - y > topRight.mod(width) - topRight / width) topRight = index
            if (x + y > bottomRight.mod(width) + bottomRight / width) bottomRight = index
            if (x - y < bottomLeft.mod(width) - bottomLeft / width) bottomLeft = index
            if (x < 3 || y < 3 || x >= width - 3 || y >= height - 3) touchesBorder = true
            if (x > 0) add(index - 1)
            if (x < width - 1) add(index + 1)
            if (y > 0) add(index - width)
            if (y < height - 1) add(index + width)
        }
        if (touchesBorder || tail <= minSize) return null
        return Component(
            tail,
            listOf(topLeft, topRight, bottomRight, bottomLeft).map { Pixel(it.mod(width), it / width) },
        )
    }

    private fun supportedEdge(
        image: ScanLuma,
        start: Pixel,
        end: Pixel,
        threshold: Int,
    ): Boolean {
        val dx = (end.x - start.x).toFloat()
        val dy = (end.y - start.y).toFloat()
        val length = hypot(dx, dy)
        if (length < 24f) return false
        val inwardX = -dy * 3 / length
        val inwardY = dx * 3 / length
        return (1..9).count { step ->
            val x = start.x + dx * step / 10
            val y = start.y + dy * step / 10
            val inside = image[(x + inwardX).toInt(), (y + inwardY).toInt()]
            val outside = image[(x - inwardX).toInt(), (y - inwardY).toInt()]
            inside >= threshold && outside < threshold && inside - outside >= 30
        } >= 7
    }

    private fun hasInk(
        image: ScanLuma,
        corners: List<Pixel>,
        threshold: Int,
        qrAreas: List<ScanArea>,
    ): Boolean {
        var darkPixels = 0
        var rowsWithInk = 0
        for (row in 1..24) {
            val y = row / 25f
            var transitions = 0
            for (column in 1..48) {
                val x = column / 49f
                val topX = corners[0].x + (corners[1].x - corners[0].x) * x
                val topY = corners[0].y + (corners[1].y - corners[0].y) * x
                val bottomX = corners[3].x + (corners[2].x - corners[3].x) * x
                val bottomY = corners[3].y + (corners[2].y - corners[3].y) * x
                val px = (topX + (bottomX - topX) * y).toInt()
                val py = (topY + (bottomY - topY) * y).toInt()
                if (qrAreas.any { it.contains(px.toFloat() / image.width, py.toFloat() / image.height) }) continue
                val center = image[px, py]
                if (center < threshold - 12) darkPixels++
                if (center - image[px + 2, py] >= 45 || image[px - 2, py] - center >= 45) transitions++
            }
            if (transitions >= 3) rowsWithInk++
        }
        return darkPixels in 15..500 && rowsWithInk >= 3
    }
}

/** Main-thread shutter policy. A missed automatic shot leaves the manual shutter ready. */
internal class ReceiptScanGate {
    private enum class State { STARTING, READY, CAPTURING, CLOSED }

    private var state = State.STARTING
    private var anchor: DocumentOutline? = null
    private var since = 0L
    private var last = 0L
    private var frames = 0
    private var autoAttempted = false

    val ready: Boolean get() = state == State.READY

    fun enable() {
        if (state == State.STARTING) state = State.READY
    }

    fun observe(
        evidence: DocumentEvidence?,
        frameAt: Long,
        now: Long,
    ): Boolean {
        if (!ready || now - frameAt > 400) return false
        val outline = evidence?.takeIf { it.readable }?.outline
        val moved = outline == null || anchor?.staysNear(outline) != true
        if (moved || frameAt - last !in 1..550) {
            anchor = outline
            since = frameAt
            frames = 0
        }
        if (moved) autoAttempted = false
        last = frameAt
        if (outline == null || autoAttempted) return false
        frames++
        if (frames < 4 || frameAt - since < 700) return false
        autoAttempted = true
        return true
    }

    fun start(): Boolean {
        if (!ready) return false
        state = State.CAPTURING
        return true
    }

    fun retry() {
        if (state == State.CAPTURING) state = State.READY
    }

    fun close() {
        state = State.CLOSED
        anchor = null
    }
}
