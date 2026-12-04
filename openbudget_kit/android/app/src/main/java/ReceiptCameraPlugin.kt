package com.openbudget.app

import android.Manifest
import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.Intent
import android.content.pm.PackageManager
import android.provider.MediaStore
import androidx.core.content.ContextCompat
import androidx.core.content.FileProvider
import dev.leptoskit.bridge.NativeActivityResultHost
import dev.leptoskit.bridge.NativePermissionHost
import dev.leptoskit.bridge.NativePlugin
import dev.leptoskit.bridge.PluginException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.File
import java.io.IOException
import java.nio.ByteBuffer

/** Owns the destination of exactly one camera capture. The guest supplies no path. */
internal class ReceiptCameraPlugin(
    private val activity: Activity,
    private val host: NativeActivityResultHost,
    private val permissions: NativePermissionHost,
) : NativePlugin {
    override val name = "receipt-camera"
    override val methods = intArrayOf(0, 1)
    private var busy = false

    override suspend fun invoke(
        method: Int,
        payload: ByteBuffer,
    ): ByteArray {
        if (method !in methods || payload.hasRemaining()) throw PluginException(PluginException.INVALID_ARGUMENT)
        if (busy) throw PluginException(PluginException.BUSY)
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
}
