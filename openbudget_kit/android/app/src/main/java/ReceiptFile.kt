package com.openbudget.app

import java.io.File
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URI
import java.nio.ByteBuffer
import java.nio.ByteOrder

/**
 * The wire and storage rules for the native receipt-file picker.
 *
 * A file small enough for one bridge reply is returned as bytes. A larger
 * one is copied into app storage and only its token crosses the bridge; the
 * upload then streams that copy to the server's private capability. The
 * guest never holds or decodes the original, so the old bridge ceiling does
 * not decide what a person may choose.
 */
internal object ReceiptFile {
    const val PICK = 0
    const val UPLOAD = 1
    const val FORGET = 2

    const val SMALL_BYTES = 4 * 1024 * 1024
    const val MAX_BYTES = 12 * 1024 * 1024
    const val MAX_NAME_BYTES = 4096
    const val MAX_MIME_BYTES = 256
    const val CHUNK_BYTES = 64 * 1024

    private const val STORAGE_PATH = "/serverpod_cloud_storage"
    private val TOKEN = Regex("[A-Za-z0-9._-]{1,128}")

    data class TooLarge(
        val name: String,
        val mime: String,
        val size: Long,
    )

    data class Selected(
        val name: String,
        val mime: String,
        val size: Long,
        val bytes: ByteArray?,
        val token: String?,
    )

    data class Upload(
        val origin: String,
        val url: String,
        val token: String,
        val size: Long,
    )

    fun readLimit(payload: ByteBuffer): Int {
        if (payload.remaining() != 4) throw IllegalArgumentException("picker request")
        val limit = payload.order(ByteOrder.LITTLE_ENDIAN).int
        if (limit !in 0..MAX_BYTES) throw IllegalArgumentException("picker limit")
        return limit
    }

    fun decodeUpload(payload: ByteBuffer): Upload {
        val buffer = payload.order(ByteOrder.LITTLE_ENDIAN)
        val origin = readText(buffer)
        val url = readText(buffer)
        val token = readText(buffer)
        if (buffer.remaining() != 8) throw IllegalArgumentException("upload request")
        val low = buffer.int.toLong() and 0xffffffffL
        val high = buffer.int.toLong() and 0xffffffffL
        val size = low or (high shl 32)
        if (size !in 1..MAX_BYTES.toLong()) throw IllegalArgumentException("upload size")
        return Upload(origin, url, token, size)
    }

    fun encode(selected: Selected): ByteArray {
        val name = selected.name.toByteArray(Charsets.UTF_8)
        val mime = selected.mime.toByteArray(Charsets.UTF_8)
        if (name.isEmpty() || name.size > MAX_NAME_BYTES || mime.size > MAX_MIME_BYTES) {
            throw IllegalArgumentException("selected file metadata")
        }
        val token = selected.token?.toByteArray(Charsets.UTF_8)
        val bytes = selected.bytes
        var capacity = 4 + 4 + name.size + 4 + mime.size + 8
        if (bytes != null) capacity += 4 + bytes.size
        if (token != null) capacity += 4 + token.size
        val buffer = ByteBuffer.allocate(capacity).order(ByteOrder.LITTLE_ENDIAN)
        buffer.putInt(if (selected.token != null) 1 else 0)
        buffer.putInt(name.size).put(name)
        buffer.putInt(mime.size).put(mime)
        buffer.putInt(selected.size.toInt())
        buffer.putInt((selected.size ushr 32).toInt())
        when {
            bytes != null -> buffer.putInt(bytes.size).put(bytes)
            token != null -> buffer.putInt(token.size).put(token)
        }
        return buffer.array()
    }

    fun encodeTooLarge(tooLarge: TooLarge): ByteArray {
        val name = tooLarge.name.toByteArray(Charsets.UTF_8)
        val mime = tooLarge.mime.toByteArray(Charsets.UTF_8)
        val buffer =
            ByteBuffer
                .allocate(4 + 4 + name.size + 4 + mime.size + 8)
                .order(ByteOrder.LITTLE_ENDIAN)
        buffer.putInt(2)
        buffer.putInt(name.size).put(name)
        buffer.putInt(mime.size).put(mime)
        buffer.putInt(tooLarge.size.toInt())
        buffer.putInt((tooLarge.size ushr 32).toInt())
        return buffer.array()
    }

    fun encodeSent(size: Long): ByteArray =
        ByteBuffer
            .allocate(8)
            .order(ByteOrder.LITTLE_ENDIAN)
            .putLong(size)
            .array()

    fun decodeToken(payload: ByteBuffer): String {
        val token = readText(payload.order(ByteOrder.LITTLE_ENDIAN))
        if (payload.hasRemaining() || !validToken(token)) throw IllegalArgumentException("token")
        return token
    }

    fun validToken(token: String): Boolean = TOKEN.matches(token) && !token.contains("..")

    /**
     * Streams [file] to [url] and returns the server's 200/204. The URL is
     * the private capability the server issued for this exact stage; it is
     * rewritten to the configured origin before it reaches this method.
     */
    fun upload(
        origin: String,
        url: String,
        token: String,
        file: File,
        size: Long,
    ) {
        if (!validToken(token) || !file.isFile || file.length() != size || size !in 1..MAX_BYTES.toLong()) {
            throw IllegalArgumentException("staged file")
        }
        val destination = sameOrigin(origin, url)
        val connection = destination.toURL().openConnection() as HttpURLConnection
        try {
            connection.requestMethod = "POST"
            connection.connectTimeout = 30_000
            connection.readTimeout = 60_000
            connection.doOutput = true
            connection.setFixedLengthStreamingMode(size)
            connection.setRequestProperty("Content-Type", "application/octet-stream")
            connection.outputStream.use { output ->
                file.inputStream().buffered(CHUNK_BYTES).use { input ->
                    val buffer = ByteArray(CHUNK_BYTES)
                    var sent = 0L
                    while (true) {
                        val count = input.read(buffer)
                        if (count < 0) break
                        if (count == 0) throw IOException("empty read")
                        output.write(buffer, 0, count)
                        sent += count
                    }
                    if (sent != size) throw IOException("staged file changed")
                }
            }
            val status = connection.responseCode
            if (status != HttpURLConnection.HTTP_OK && status != HttpURLConnection.HTTP_NO_CONTENT) {
                throw IOException("upload refused")
            }
            connection.inputStream?.use { it.readBytes() }
        } finally {
            connection.disconnect()
        }
    }

    /** Accepts only the configured API origin and a private upload capability. */
    fun sameOrigin(
        origin: String,
        url: String,
    ): URI {
        val allowed = URI(origin)
        val destination = URI(url)
        if (destination.scheme != "https" && !(destination.scheme == "http" && loopback(destination.host))) {
            throw IllegalArgumentException("upload destination")
        }
        if (destination.scheme != allowed.scheme ||
            destination.host != allowed.host ||
            effectivePort(destination) != effectivePort(allowed)
        ) {
            throw IllegalArgumentException("upload origin")
        }
        if (destination.path != STORAGE_PATH) throw IllegalArgumentException("upload path")
        val query = parseQuery(destination.rawQuery)
        if (query["method"] != "upload" || query["storage"] != "private" || !query.containsKey("key")) {
            throw IllegalArgumentException("upload capability")
        }
        return destination
    }

    fun forget(
        directory: File,
        token: String,
    ) {
        if (!validToken(token)) return
        val file = File(directory, token)
        if (file.parentFile?.canonicalFile == directory.canonicalFile) file.delete()
    }

    private fun loopback(host: String?): Boolean = host in setOf("localhost", "127.0.0.1", "::1", "[::1]")

    private fun effectivePort(uri: URI): Int =
        if (uri.port >= 0) {
            uri.port
        } else if (uri.scheme == "https") {
            443
        } else {
            80
        }

    private fun parseQuery(raw: String?): Map<String, String> =
        raw
            .orEmpty()
            .split('&')
            .filter { it.isNotEmpty() }
            .associate { pair ->
                val key = pair.substringBefore('=')
                key to pair.substringAfter('=', "")
            }

    private fun readText(buffer: ByteBuffer): String {
        if (buffer.remaining() < 4) throw IllegalArgumentException("upload request")
        val length = buffer.int
        if (length < 0 || length > MAX_NAME_BYTES || buffer.remaining() < length) {
            throw IllegalArgumentException("upload request")
        }
        val bytes = ByteArray(length)
        buffer.get(bytes)
        return bytes.toString(Charsets.UTF_8)
    }
}
