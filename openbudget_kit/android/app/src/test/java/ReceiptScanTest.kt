package com.openbudget.app

import com.google.zxing.BarcodeFormat
import com.google.zxing.EncodeHintType
import com.google.zxing.qrcode.QRCodeWriter
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import java.nio.ByteBuffer
import java.nio.ByteOrder

class ReceiptScanTest {
    @Test
    fun clearPaperOffersAnOutlineWhileBlankAndLowContrastSubjectsDoNotAutoCapture() {
        val detector = ReceiptDocumentDetector()
        val print = detector.detect(paper())
        assertNotNull(print)
        checkNotNull(print)
        assertTrue(print.readable)
        assertEquals(0.27f, print.outline.topLeft.x, 0.02f)
        assertEquals(0.87f, print.outline.bottomRight.y, 0.02f)

        val blank = detector.detect(paper(ink = false))
        assertNotNull(blank)
        assertFalse(checkNotNull(blank).readable)
        assertNull(detector.detect(paper(background = 222)))
        assertNull(detector.detect(paper(paperLeft = 1)))
    }

    @Test
    fun automaticShutterRequiresFreshStableReadableFramesAndRemainsManualAfterAMiss() {
        val gate = ReceiptScanGate()
        val document = checkNotNull(ReceiptDocumentDetector().detect(paper()))
        assertFalse(gate.start())
        gate.enable()
        assertFalse(gate.observe(document, 100, 701))
        assertFalse(gate.observe(document.copy(readable = false), 800, 800))
        listOf(1000L, 1180L, 1360L, 1540L).forEach { assertFalse(gate.observe(document, it, it)) }
        assertTrue(gate.observe(document, 1720, 1720))
        assertTrue(gate.start())
        assertFalse(gate.start())
        assertFalse(gate.observe(document, 1900, 1900))
        gate.retry()
        (2500L..3580L step 180).forEach { assertFalse(gate.observe(document, it, it)) }
        assertTrue(gate.start())
        gate.close()
        gate.retry()
        gate.enable()
        assertFalse(gate.start())
    }

    @Test
    fun aMovingOrMissingDocumentRestartsTheShutterTimer() {
        val detector = ReceiptDocumentDetector()
        val document = checkNotNull(detector.detect(paper()))
        val moved = checkNotNull(detector.detect(paper(paperLeft = 28)))
        val gate = ReceiptScanGate()
        gate.enable()
        listOf(100L, 280L, 460L, 640L).forEach { assertFalse(gate.observe(document, it, it)) }
        assertFalse(gate.observe(moved, 820, 820))
        assertFalse(gate.observe(null, 1000, 1000))
        listOf(1180L, 1360L, 1540L, 1720L).forEach { assertFalse(gate.observe(moved, it, it)) }
        assertTrue(gate.observe(moved, 1900, 1900))
    }

    @Test
    fun bundledQrDecoderReadsExactUtf8AndIgnoresBlankFrames() {
        val payloads = listOf("https://example.invalid/receipt/OB-2026-SYNTHETIC", "Magasin été · £14.00")
        val width = 460
        val height = 240
        val pixels = ByteArray(width * height) { 255.toByte() }
        assertTrue(ScanQr.decode(ScanLuma(pixels, width, height)).isEmpty())
        val writer = QRCodeWriter()
        payloads.forEachIndexed { index, payload ->
            val qr = writer.encode(payload, BarcodeFormat.QR_CODE, 180, 180, mapOf(EncodeHintType.CHARACTER_SET to "UTF-8"))
            for (y in 0 until qr.height) {
                for (x in 0 until qr.width) {
                    if (qr[x, y]) pixels[(y + 30) * width + x + 25 + index * 225] = 0
                }
            }
        }
        val frame = ScanLuma(pixels, width, height)
        assertEquals(payloads.toSet(), ScanQr.decode(frame).map { it.text }.toSet())
    }

    @Test
    fun aQrPrintedOnAnOtherwiseBlankCardIsNotReadableDocumentEvidence() {
        val frame = paper(ink = false)
        val qr = QRCodeWriter().encode("https://example.invalid/", BarcodeFormat.QR_CODE, 74, 74)
        for (y in 0 until qr.height) {
            for (x in 0 until qr.width) {
                if (qr[x, y]) frame.pixels[(y + 70) * frame.width + x + 52] = 0
            }
        }
        val code = ScanQr.decode(frame).single()
        assertEquals("https://example.invalid/", code.text)
        val result = ReceiptDocumentDetector().detect(frame, listOf(checkNotNull(code.area)))
        assertFalse(checkNotNull(result).readable)
    }

    @Test
    fun wireResultEnforcesJpegAndQrBoundsWithoutTruncatingText() {
        val jpeg = ByteArray(4 * 1024 * 1024) { it.toByte() }
        val limit = "é".repeat(1024)
        val qr = listOf("", "$limit!", limit, limit, "https://example.invalid/", "ABC", "Z", "later")
        val reply = ByteBuffer.wrap(ReceiptScanResult(jpeg, qr).encode()).order(ByteOrder.LITTLE_ENDIAN)
        assertEquals(jpeg.size, reply.int)
        val received = ByteArray(jpeg.size).also(reply::get)
        assertTrue(jpeg.contentEquals(received))
        assertEquals(4, reply.get().toInt())
        val texts =
            List(4) {
                val size = reply.short.toInt()
                ByteArray(size).also(reply::get).decodeToString()
            }
        assertEquals(listOf(limit, "https://example.invalid/", "ABC", "Z"), texts)
        assertFalse(reply.hasRemaining())
        assertThrows(IllegalArgumentException::class.java) { ReceiptScanResult(ByteArray(jpeg.size + 1), emptyList()) }
        assertThrows(IllegalArgumentException::class.java) { ReceiptScanResult(ByteArray(0), emptyList()) }
    }

    @Test
    fun closingTheSessionDiscardsLateResultsAndAllowsASeparateCapture() {
        val first = checkNotNull(ReceiptScanSession.open())
        var closed = false
        try {
            assertNull(ReceiptScanSession.open())
            assertNull(ReceiptScanSession.attach("wrong token") {})
            assertSame(first, ReceiptScanSession.attach(first.token) { closed = true })
            assertNull(ReceiptScanSession.attach(first.token) {})
        } finally {
            first.close()
        }
        assertTrue(closed)
        assertNull(ReceiptScanSession.attach(first.token) {})
        val scan = ReceiptScanResult(byteArrayOf(1), emptyList())
        assertFalse(first.complete(scan))
        val second = checkNotNull(ReceiptScanSession.open())
        try {
            assertTrue(second.complete(scan))
            assertFalse(second.complete(scan))
            assertSame(scan, second.takeResult())
            assertNull(second.takeResult())
        } finally {
            second.close()
        }
    }

    private fun paper(
        ink: Boolean = true,
        background: Int = 45,
        paperLeft: Int = 48,
    ): ScanLuma {
        val width = 180
        val height = 220
        val pixels = ByteArray(width * height) { background.toByte() }
        for (y in 26..192) {
            for (x in paperLeft..129) {
                val printed = ink && y in 47..175 && y.mod(13) in 4..7 && x in 53..122 && x.mod(7) < 4
                pixels[y * width + x] = if (printed) 50 else 238.toByte()
            }
        }
        return ScanLuma(pixels, width, height)
    }
}
