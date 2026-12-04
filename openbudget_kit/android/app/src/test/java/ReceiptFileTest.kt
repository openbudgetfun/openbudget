package com.openbudget.app

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File
import java.net.ServerSocket
import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlin.concurrent.thread

class ReceiptFileTest {
    @Test
    fun pickerLimitIsReadAndBounded() {
        val payload = ByteBuffer.allocate(4).order(ByteOrder.LITTLE_ENDIAN)
        payload.putInt(12 * 1024 * 1024).flip()
        assertEquals(12 * 1024 * 1024, ReceiptFile.readLimit(payload))
        val tooLarge = ByteBuffer.allocate(4).order(ByteOrder.LITTLE_ENDIAN)
        tooLarge.putInt(12 * 1024 * 1024 + 1).flip()
        assertThrows(IllegalArgumentException::class.java) { ReceiptFile.readLimit(tooLarge) }
    }

    @Test
    fun stagedReplyCarriesTheExactSizeAndTokenWithoutTheFile() {
        val reply =
            ByteBuffer
                .wrap(
                    ReceiptFile.encode(
                        ReceiptFile.Selected("Camera.JPG", "image/jpeg", 8L * 1024 * 1024, null, "token-1"),
                    ),
                ).order(ByteOrder.LITTLE_ENDIAN)
        assertEquals(1, reply.int)
        val name = ByteArray(reply.int).also { reply.get(it) }.decodeToString()
        val mime = ByteArray(reply.int).also { reply.get(it) }.decodeToString()
        val size = (reply.int.toLong() and 0xffffffffL) or ((reply.int.toLong() and 0xffffffffL) shl 32)
        val token = ByteArray(reply.int).also { reply.get(it) }.decodeToString()
        assertEquals("Camera.JPG", name)
        assertEquals("image/jpeg", mime)
        assertEquals(8L * 1024 * 1024, size)
        assertEquals("token-1", token)
    }

    @Test
    fun streamsExactlyEightMebibytesOverHttp() {
        val bytes = ByteArray(8 * 1024 * 1024) { (it * 31).toByte() }
        val received = serveOnce()
        val file = File.createTempFile("receipt-", ".jpg").apply { writeBytes(bytes) }
        try {
            val (origin, url, server, body) = received
            ReceiptFile.upload(origin, url, file.name, file, bytes.size.toLong())
            server.join(3000)
            assertArrayEquals(bytes, body())
        } finally {
            file.delete()
        }
    }

    @Test
    fun refusesAFileAboveTheServerLimitBeforeOpeningAConnection() {
        val file = File.createTempFile("receipt-", ".jpg").apply { writeBytes(ByteArray(12 * 1024 * 1024 + 1)) }
        try {
            assertThrows(IllegalArgumentException::class.java) {
                ReceiptFile.upload(
                    "https://api.openbudget.app",
                    "https://api.openbudget.app/serverpod_cloud_storage?method=upload&storage=private&key=x",
                    file.name,
                    file,
                    12L * 1024 * 1024 + 1,
                )
            }
        } finally {
            file.delete()
        }
    }

    @Test
    fun onlyAPrivateCapabilityOnTheConfiguredOriginIsAccepted() {
        ReceiptFile.sameOrigin(
            "https://api.openbudget.app",
            "https://api.openbudget.app/serverpod_cloud_storage?method=upload&storage=private&key=x",
        )
        assertThrows(IllegalArgumentException::class.java) {
            ReceiptFile.sameOrigin(
                "https://api.openbudget.app",
                "https://evil.invalid/serverpod_cloud_storage?method=upload&storage=private&key=x",
            )
        }
        assertThrows(IllegalArgumentException::class.java) {
            ReceiptFile.sameOrigin(
                "https://api.openbudget.app",
                "https://api.openbudget.app/serverpod_cloud_storage?method=download&storage=private&key=x",
            )
        }
    }

    private data class Fixture(
        val origin: String,
        val url: String,
        val server: Thread,
        val body: () -> ByteArray,
    )

    /** One loopback request; it returns the URL and the exact bytes it read. */
    private fun serveOnce(): Fixture {
        val listener = ServerSocket(0)
        val bytes = arrayOfNulls<ByteArray>(1)
        val thread =
            thread(start = true, isDaemon = true) {
                listener.accept().use { socket ->
                    val input = socket.getInputStream().buffered()
                    var length = 0
                    while (true) {
                        val line = readLine(input) ?: break
                        if (line.isEmpty()) break
                        if (line.startsWith("Content-Length:", ignoreCase = true)) {
                            length = line.substringAfter(':').trim().toInt()
                        }
                    }
                    val body = ByteArray(length)
                    var offset = 0
                    while (offset < length) {
                        val read = input.read(body, offset, length - offset)
                        if (read < 0) break
                        offset += read
                    }
                    bytes[0] = body
                    socket.getOutputStream().write(
                        "HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".toByteArray(),
                    )
                    socket.getOutputStream().flush()
                }
                listener.close()
            }
        val origin = "http://127.0.0.1:${listener.localPort}"
        return Fixture(
            origin,
            "$origin/serverpod_cloud_storage?method=upload&storage=private&key=test",
            thread,
        ) { bytes[0] ?: ByteArray(0) }
    }

    private fun readLine(input: java.io.InputStream): String? {
        val line = StringBuilder()
        while (true) {
            val value = input.read()
            if (value < 0) return if (line.isEmpty()) null else line.toString()
            if (value == '\n'.code) return line.toString().removeSuffix("\r")
            line.append(value.toChar())
        }
    }
}
