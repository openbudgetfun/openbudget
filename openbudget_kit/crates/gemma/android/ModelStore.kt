package dev.leptoskit.plugins.gemma

import android.content.Context
import android.net.Uri
import android.os.StatFs
import android.provider.OpenableColumns
import android.system.Os
import dev.leptoskit.bridge.PluginException
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import java.io.File
import java.security.MessageDigest

/** Imports the pinned vision model into private storage without buffering or backing up its weights. */
internal class ModelStore(
    private val context: Context,
) {
    private val directory get() = File(context.noBackupFilesDir, "gemma")
    val file get() = File(directory, MODEL_NAME)

    /** Only this store can create the final file, after verifying its bytes. */
    fun installed(): Boolean = file.isFile && file.length() == MODEL_BYTES

    /** Copies to a temporary file and publishes the verified model atomically. */
    suspend fun import(uri: Uri): Int {
        if (installed()) return OK
        if (uri.scheme != "content") return INCOMPATIBLE

        val resolver = context.contentResolver
        val offeredSize =
            resolver.query(uri, arrayOf(OpenableColumns.SIZE), null, null, null)?.use {
                if (it.moveToFirst() && !it.isNull(0)) it.getLong(0) else null
            }
        if (offeredSize != null && offeredSize != MODEL_BYTES) return INCOMPATIBLE

        val staging = File(directory, "$MODEL_NAME.part")
        directory.mkdirs()
        // A process killed during import can leave a partial copy behind.
        if (staging.exists() && !staging.delete()) throw PluginException(PluginException.NATIVE)
        if (StatFs(directory.path).availableBytes < MODEL_BYTES) return NO_SPACE

        try {
            val digest = MessageDigest.getInstance("SHA-256")
            var copied = 0L
            val input = resolver.openInputStream(uri) ?: throw PluginException(PluginException.NATIVE)

            input.use { source ->
                staging.outputStream().use { destination ->
                    val buffer = ByteArray(1024 * 1024)
                    while (true) {
                        currentCoroutineContext().ensureActive()
                        val count = source.read(buffer)
                        if (count < 0) break
                        copied += count
                        if (copied > MODEL_BYTES) return INCOMPATIBLE

                        digest.update(buffer, 0, count)
                        destination.write(buffer, 0, count)
                    }
                    if (copied != MODEL_BYTES || !digest.digest().contentEquals(MODEL_SHA256)) {
                        return INCOMPATIBLE
                    }
                    destination.fd.sync()
                }
            }

            currentCoroutineContext().ensureActive()
            Os.rename(staging.path, file.path)
            return OK
        } finally {
            staging.delete()
        }
    }

    companion object {
        const val OK = 0
        const val INCOMPATIBLE = 2
        const val NO_SPACE = 3
        private const val MODEL_NAME = "gemma-4-E2B-it.litertlm"
        private const val MODEL_BYTES = 2_583_085_056L
        private val MODEL_SHA256 =
            "ab7838cdfc8f77e54d8ca45eadceb20452d9f01e4bfade03e5dce27911b27e42".hexToByteArray()
    }
}
