package com.openbudget.app

import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.os.Looper
import android.provider.OpenableColumns
import dev.leptoskit.bridge.NativeActivityResultHost
import dev.leptoskit.bridge.NativePlugin
import dev.leptoskit.bridge.PluginException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.File
import java.io.IOException
import java.nio.ByteBuffer
import java.util.UUID

/**
 * Picks one receipt file and, when it is too large for one bridge reply,
 * keeps a bounded copy in app storage so the upload can stream it.
 *
 * The picker never asks for a broad gallery permission. The copy lives only
 * until the guest has uploaded and kept it, or the app's cache is cleared.
 */
internal class ReceiptFilePlugin(
    private val activity: Activity,
    private val host: NativeActivityResultHost,
) : NativePlugin {
    override val name = "receipt-file"
    override val methods = intArrayOf(ReceiptFile.PICK, ReceiptFile.UPLOAD, ReceiptFile.FORGET)

    override suspend fun invoke(
        method: Int,
        payload: ByteBuffer,
    ): ByteArray {
        check(Looper.myLooper() == Looper.getMainLooper()) { "receipt-file requires the UI thread" }
        return try {
            when (method) {
                ReceiptFile.PICK -> {
                    pick(ReceiptFile.readLimit(payload))
                }

                ReceiptFile.UPLOAD -> {
                    upload(ReceiptFile.decodeUpload(payload))
                }

                ReceiptFile.FORGET -> {
                    ReceiptFile.forget(directory(), ReceiptFile.decodeToken(payload))
                    ByteArray(0)
                }

                else -> {
                    throw PluginException(PluginException.UNAVAILABLE)
                }
            }
        } catch (error: IllegalArgumentException) {
            throw PluginException(PluginException.INVALID_ARGUMENT, error)
        } catch (error: SecurityException) {
            throw PluginException(PluginException.PERMISSION_DENIED, error)
        } catch (error: IOException) {
            throw PluginException(PluginException.NATIVE, error)
        }
    }

    private suspend fun pick(limit: Int): ByteArray {
        val intent =
            Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
                addCategory(Intent.CATEGORY_OPENABLE)
                type = "*/*"
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
        val result = host.launchPluginActivity(intent)
        if (result.resultCode == Activity.RESULT_CANCELED) throw PluginException(PluginException.CANCELLED)
        if (result.resultCode != Activity.RESULT_OK) throw PluginException(PluginException.NATIVE)
        val uri = result.data?.data ?: throw PluginException(PluginException.NATIVE)
        if (uri.scheme != "content" && uri.scheme != "file") {
            throw PluginException(PluginException.INVALID_ARGUMENT)
        }
        return withContext(Dispatchers.IO) { read(uri, limit) }
    }

    private fun read(
        uri: Uri,
        limit: Int,
    ): ByteArray {
        val resolver = activity.contentResolver
        val (name, known) = metadata(uri)
        val mime = resolver.getType(uri)?.takeIf { it.isNotBlank() } ?: mimeOf(name)

        if (known != null && known > limit) {
            return ReceiptFile.encodeTooLarge(ReceiptFile.TooLarge(name, mime, known))
        }

        val directory = directory()
        val token = "${UUID.randomUUID()}.${extension(name, mime)}"
        val destination = File(directory, token)
        var total = 0L
        try {
            val input = resolver.openInputStream(uri) ?: throw IOException("no stream")
            input.use { source ->
                destination.outputStream().buffered(ReceiptFile.CHUNK_BYTES).use { target ->
                    val buffer = ByteArray(ReceiptFile.CHUNK_BYTES)
                    while (true) {
                        val count = source.read(buffer)
                        if (count < 0) break
                        if (count == 0) continue
                        total += count
                        if (total > limit) {
                            throw TooLargeRead()
                        }
                        target.write(buffer, 0, count)
                    }
                }
            }
            if (total == 0L) throw IOException("empty file")

            if (total <= ReceiptFile.SMALL_BYTES) {
                val bytes = destination.readBytes()
                destination.delete()
                return ReceiptFile.encode(
                    ReceiptFile.Selected(name, mime, total, bytes, null),
                )
            }
            return ReceiptFile.encode(
                ReceiptFile.Selected(name, mime, total, null, token),
            )
        } catch (error: TooLargeRead) {
            destination.delete()
            return ReceiptFile.encodeTooLarge(
                ReceiptFile.TooLarge(name, mime, known ?: (limit + 1L)),
            )
        } catch (error: Throwable) {
            destination.delete()
            throw error
        }
    }

    private suspend fun upload(upload: ReceiptFile.Upload): ByteArray {
        val file = File(directory(), upload.token)
        withContext(Dispatchers.IO) {
            ReceiptFile.upload(upload.origin, upload.url, upload.token, file, upload.size)
        }
        return ReceiptFile.encodeSent(upload.size)
    }

    private fun directory(): File {
        val directory = File(activity.cacheDir, "receipt-file")
        if (!directory.isDirectory && !directory.mkdirs()) throw IOException("no receipt-file cache")
        return directory
    }

    private fun metadata(uri: Uri): Pair<String, Long?> {
        val resolver = activity.contentResolver
        val columns = arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE)
        resolver.query(uri, columns, null, null, null)?.use { cursor ->
            if (cursor.moveToFirst()) {
                val nameIndex = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME)
                val sizeIndex = cursor.getColumnIndex(OpenableColumns.SIZE)
                val name =
                    if (nameIndex >= 0 && !cursor.isNull(nameIndex)) {
                        cursor.getString(nameIndex)
                    } else {
                        uri.lastPathSegment ?: "receipt"
                    }
                val size =
                    if (sizeIndex >= 0 && !cursor.isNull(sizeIndex)) cursor.getLong(sizeIndex) else null
                return name to size
            }
        }
        return (uri.lastPathSegment ?: "receipt") to null
    }

    private fun mimeOf(name: String): String =
        when (name.substringAfterLast('.', "").lowercase()) {
            "jpg", "jpeg" -> "image/jpeg"
            "png" -> "image/png"
            "pdf" -> "application/pdf"
            else -> "application/octet-stream"
        }

    private fun extension(
        name: String,
        mime: String,
    ): String {
        val fromName = name.substringAfterLast('.', "")
        if (fromName.length in 1..8 && fromName.all { it.isLetterOrDigit() }) return fromName.lowercase()
        return when (mime) {
            "image/jpeg" -> "jpg"
            "image/png" -> "png"
            "application/pdf" -> "pdf"
            else -> "bin"
        }
    }

    private class TooLargeRead : Exception()
}
