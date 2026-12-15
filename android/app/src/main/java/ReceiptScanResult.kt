package com.openbudget.app

import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.UUID

internal class ReceiptScanResult(
    private val jpeg: ByteArray,
    qr: List<String>,
) {
    private val qr = boundedQr(qr).map { it.encodeToByteArray() }

    init {
        require(jpeg.size in 1..MAX_JPEG_BYTES)
    }

    /** LE u32 JPEG length, JPEG, u8 QR count, then LE u16 length and UTF-8 per QR. */
    fun encode(): ByteArray =
        ByteBuffer
            .allocate(4 + jpeg.size + 1 + qr.sumOf { 2 + it.size })
            .order(ByteOrder.LITTLE_ENDIAN)
            .putInt(jpeg.size)
            .put(jpeg)
            .put(qr.size.toByte())
            .apply { qr.forEach { putShort(it.size.toShort()).put(it) } }
            .array()

    companion object {
        const val MAX_JPEG_BYTES = 4 * 1024 * 1024
        private const val MAX_QR_COUNT = 4
        private const val MAX_QR_BYTES = 2048

        fun boundedQr(texts: List<String>): List<String> =
            texts
                .asSequence()
                .filter { it.length in 1..MAX_QR_BYTES && it.encodeToByteArray().size <= MAX_QR_BYTES }
                .distinct()
                .take(MAX_QR_COUNT)
                .toList()
    }
}

/** A single main-thread handoff keeps the JPEG out of Activity extras and disk. */
internal class ReceiptScanSession private constructor() {
    val token: String = UUID.randomUUID().toString()
    private var cancelActivity: (() -> Unit)? = null
    private var result: ReceiptScanResult? = null

    fun complete(scan: ReceiptScanResult): Boolean {
        if (active !== this || result != null) return false
        result = scan
        return true
    }

    fun takeResult(): ReceiptScanResult? = result.also { result = null }

    fun detach() {
        cancelActivity = null
    }

    fun close() {
        if (active === this) active = null
        result = null
        val cancel = cancelActivity
        cancelActivity = null
        cancel?.invoke()
    }

    companion object {
        private var active: ReceiptScanSession? = null

        fun open(): ReceiptScanSession? {
            if (active != null) return null
            return ReceiptScanSession().also { active = it }
        }

        fun attach(
            token: String?,
            cancel: () -> Unit,
        ): ReceiptScanSession? {
            val session = active?.takeIf { it.token == token && it.cancelActivity == null } ?: return null
            session.cancelActivity = cancel
            return session
        }
    }
}
