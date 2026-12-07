package com.openbudget.app

import android.Manifest
import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.Uri
import android.os.Build
import android.provider.MediaStore
import androidx.core.content.ContextCompat
import androidx.core.content.FileProvider
import dev.leptoskit.bridge.NativeActivityResultHost
import dev.leptoskit.bridge.NativePermissionHost
import dev.leptoskit.bridge.NativePlugin
import dev.leptoskit.bridge.PluginException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.IOException
import java.nio.ByteBuffer

/**
 * Owns the destination of exactly one camera capture. The guest supplies no path.
 *
 * Method 0 takes one photo, method 1 opens the live receipt scanner. Methods
 * 2 to 4 scan a document of several pages: 2 opens Google's document scanner
 * and replies with the page count, 3 replies with one page's JPEG by index so
 * no reply carries more than one page, and 4 forgets the pages.
 */
internal class ReceiptCameraPlugin(
    private val activity: Activity,
    private val host: NativeActivityResultHost,
    private val permissions: NativePermissionHost,
) : NativePlugin {
    override val name = "receipt-camera"
    override val methods = intArrayOf(0, 1, 2, 3, 4)
    private var busy = false
    private var pages: List<ByteArray> = emptyList()

    override suspend fun invoke(
        method: Int,
        payload: ByteBuffer,
    ): ByteArray {
        if (method !in methods) throw PluginException(PluginException.INVALID_ARGUMENT)
        if (method == 3) return page(payload)
        if (payload.hasRemaining()) throw PluginException(PluginException.INVALID_ARGUMENT)
        if (method == 4) {
            pages = emptyList()
            return ByteArray(0)
        }
        if (busy) throw PluginException(PluginException.BUSY)
        if (method == 2) return document()
        busy = true
        try {
            requireCameraPermission()
            return if (method == 0) photo() else scan()
        } catch (error: ActivityNotFoundException) {
            throw PluginException(PluginException.UNAVAILABLE, error)
        } catch (error: SecurityException) {
            throw PluginException(PluginException.PERMISSION_DENIED, error)
        } catch (error: IOException) {
            throw PluginException(PluginException.NATIVE, error)
        } finally {
            busy = false
        }
    }

    private fun page(payload: ByteBuffer): ByteArray {
        if (payload.remaining() != 1) throw PluginException(PluginException.INVALID_ARGUMENT)
        val index = payload.get().toInt() and 0xff
        return pages.getOrNull(index) ?: throw PluginException(PluginException.INVALID_ARGUMENT)
    }

    /** Scans pages with Google's scanner, which asks for the camera itself. */
    private suspend fun document(): ByteArray {
        busy = true
        pages = emptyList()
        try {
            val result = host.launchPluginActivity(Intent(activity, DocumentScanActivity::class.java))
            when (result.resultCode) {
                Activity.RESULT_OK -> {}

                Activity.RESULT_CANCELED -> {
                    throw PluginException(PluginException.CANCELLED)
                }

                Activity.RESULT_FIRST_USER -> {
                    val code = result.data?.getIntExtra(DocumentScanActivity.EXTRA_FAILURE, PluginException.NATIVE)
                    throw PluginException(code ?: PluginException.NATIVE)
                }

                else -> {
                    throw PluginException(PluginException.NATIVE)
                }
            }
            val uris = result.data?.scannedPages().orEmpty()
            if (uris.isEmpty()) throw PluginException(PluginException.CANCELLED)
            pages =
                withContext(Dispatchers.IO) {
                    uris.take(DocumentScanActivity.MAX_PAGES).map { uri ->
                        try {
                            smallJpeg(uri)
                        } finally {
                            forget(uri)
                        }
                    }
                }
            return byteArrayOf(pages.size.toByte())
        } catch (error: ActivityNotFoundException) {
            throw PluginException(PluginException.UNAVAILABLE, error)
        } catch (error: IOException) {
            throw PluginException(PluginException.NATIVE, error)
        } finally {
            busy = false
        }
    }

    @Suppress("DEPRECATION")
    private fun Intent.scannedPages(): List<Uri> =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            getParcelableArrayListExtra(DocumentScanActivity.EXTRA_PAGES, Uri::class.java)
        } else {
            getParcelableArrayListExtra(DocumentScanActivity.EXTRA_PAGES)
        }.orEmpty()

    /**
     * One page as a JPEG at most [PAGE_LONG_SIDE] pixels on its long side, so
     * a scan of many pages stays one small PDF. The scanner's pages are upright.
     */
    private fun smallJpeg(uri: Uri): ByteArray {
        val resolver = activity.contentResolver
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        // Decoding bounds only fills `bounds` and always returns null.
        (resolver.openInputStream(uri) ?: throw PluginException(PluginException.NATIVE))
            .use { BitmapFactory.decodeStream(it, null, bounds) }
        val longSide = maxOf(bounds.outWidth, bounds.outHeight)
        if (longSide <= 0) throw PluginException(PluginException.NATIVE)
        // `inSampleSize` starts at 0, which would divide by zero below.
        val options = BitmapFactory.Options().apply { inSampleSize = 1 }
        while (longSide / (options.inSampleSize * 2) >= PAGE_LONG_SIDE) options.inSampleSize *= 2
        val decoded =
            resolver.openInputStream(uri)?.use { BitmapFactory.decodeStream(it, null, options) }
                ?: throw PluginException(PluginException.NATIVE)
        val scale = PAGE_LONG_SIDE.toFloat() / maxOf(decoded.width, decoded.height)
        val bitmap =
            if (scale < 1f) {
                Bitmap
                    .createScaledBitmap(
                        decoded,
                        maxOf(1, (decoded.width * scale).toInt()),
                        maxOf(1, (decoded.height * scale).toInt()),
                        true,
                    ).also { if (it !== decoded) decoded.recycle() }
            } else {
                decoded
            }
        try {
            val out = ByteArrayOutputStream()
            if (!bitmap.compress(Bitmap.CompressFormat.JPEG, PAGE_QUALITY, out)) throw PluginException(PluginException.NATIVE)
            val bytes = out.toByteArray()
            if (bytes.size > ReceiptScanResult.MAX_JPEG_BYTES) throw PluginException(PluginException.TOO_LARGE)
            return bytes
        } finally {
            bitmap.recycle()
        }
    }

    /** Deletes the scanner's own copy of a page once it is read. */
    private fun forget(uri: Uri) {
        if (uri.scheme == "file") uri.path?.let { File(it).delete() }
    }

    private suspend fun requireCameraPermission() {
        val camera = Manifest.permission.CAMERA
        if (ContextCompat.checkSelfPermission(activity, camera) == PackageManager.PERMISSION_GRANTED) return
        // Android requires this grant for ACTION_IMAGE_CAPTURE once CAMERA is declared.
        val grant = permissions.requestNativePermissions(arrayOf(camera)).singleOrNull()
        if (grant != PackageManager.PERMISSION_GRANTED) throw PluginException(PluginException.PERMISSION_DENIED)
    }

    private suspend fun photo(): ByteArray {
        val directory = File(activity.cacheDir, "receipt-capture")
        if (!directory.isDirectory && !directory.mkdirs()) throw PluginException(PluginException.NATIVE)
        val file = File.createTempFile("receipt-", ".jpg", directory)
        try {
            return capture(file)
        } finally {
            file.delete()
        }
    }

    private suspend fun scan(): ByteArray {
        val session = ReceiptScanSession.open() ?: throw PluginException(PluginException.BUSY)
        try {
            val intent = Intent(activity, ReceiptScanActivity::class.java).putExtra(ReceiptScanActivity.EXTRA_SESSION, session.token)
            val result = host.launchPluginActivity(intent)
            return when (result.resultCode) {
                Activity.RESULT_OK -> {
                    val scan = session.takeResult() ?: throw PluginException(PluginException.NATIVE)
                    withContext(Dispatchers.Default) { scan.encode() }
                }

                Activity.RESULT_CANCELED -> {
                    throw PluginException(PluginException.CANCELLED)
                }

                Activity.RESULT_FIRST_USER -> {
                    val code = result.data?.getIntExtra(ReceiptScanActivity.EXTRA_FAILURE, PluginException.NATIVE)
                    throw PluginException(code ?: PluginException.NATIVE)
                }

                else -> {
                    throw PluginException(PluginException.NATIVE)
                }
            }
        } finally {
            session.close()
        }
    }

    private suspend fun capture(file: File): ByteArray {
        val uri = FileProvider.getUriForFile(activity, "${activity.packageName}.receipt-camera", file)
        val grants = Intent.FLAG_GRANT_WRITE_URI_PERMISSION or Intent.FLAG_GRANT_READ_URI_PERMISSION
        val intent =
            Intent(MediaStore.ACTION_IMAGE_CAPTURE).apply {
                putExtra(MediaStore.EXTRA_OUTPUT, uri)
                clipData = ClipData.newRawUri("Receipt photo", uri)
                addFlags(grants)
            }
        val result =
            try {
                host.launchPluginActivity(intent)
            } finally {
                activity.revokeUriPermission(uri, grants)
            }
        if (result.resultCode == Activity.RESULT_CANCELED) throw PluginException(PluginException.CANCELLED)
        if (result.resultCode != Activity.RESULT_OK) throw PluginException(PluginException.NATIVE)

        return withContext(Dispatchers.IO) {
            val length = file.length()
            if (length > ReceiptScanResult.MAX_JPEG_BYTES) throw PluginException(PluginException.TOO_LARGE)
            val bytes =
                file.inputStream().buffered().use { input ->
                    val buffer = ByteArray(length.toInt())
                    var offset = 0
                    while (offset < buffer.size) {
                        val read = input.read(buffer, offset, buffer.size - offset)
                        if (read < 0) throw PluginException(PluginException.NATIVE)
                        offset += read
                    }
                    if (input.read() != -1) throw PluginException(PluginException.TOO_LARGE)
                    buffer
                }
            if (bytes.isEmpty()) throw PluginException(PluginException.NATIVE)
            bytes
        }
    }

    private companion object {
        /** As on iOS: sharp enough to read, small enough for 40 pages in one PDF. */
        const val PAGE_LONG_SIDE = 1600
        const val PAGE_QUALITY = 75
    }
}
