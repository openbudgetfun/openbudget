package dev.leptoskit.plugins.gemma

import android.app.Activity
import android.app.ActivityManager
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.ImageDecoder
import android.os.Build
import android.os.Process
import android.os.SystemClock
import com.google.ai.edge.litertlm.Backend
import com.google.ai.edge.litertlm.Content
import com.google.ai.edge.litertlm.Contents
import com.google.ai.edge.litertlm.ConversationConfig
import com.google.ai.edge.litertlm.Engine
import com.google.ai.edge.litertlm.EngineConfig
import com.google.ai.edge.litertlm.LogSeverity
import com.google.ai.edge.litertlm.SamplerConfig
import com.google.ai.edge.litertlm.ThinkingConfig
import dev.leptoskit.bridge.NativeActivityResultHost
import dev.leptoskit.bridge.NativePlugin
import dev.leptoskit.bridge.PluginException
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.withContext
import java.io.ByteArrayOutputStream
import java.nio.ByteBuffer

/** Android's local receipt-suggestion host, with one import or inference active per process. */
class GemmaPlugin(
    context: Context,
) : NativePlugin {
    override val name = "gemma"
    override val methods = intArrayOf(AVAILABILITY, INSTALL, SUGGEST)

    private val picker = context as? NativeActivityResultHost
    private val app = context.applicationContext
    private val store = ModelStore(app)
    private val eligible =
        Build.VERSION.SDK_INT >= Build.VERSION_CODES.P &&
            Process.is64Bit() &&
            Build.SUPPORTED_64_BIT_ABIS.any { it == "arm64-v8a" || it == "x86_64" } &&
            !app.getSystemService(ActivityManager::class.java).isLowRamDevice
    private var runtimeUnavailable = false
    private var active: Job? = null

    override fun close() {
        active?.cancel()
    }

    override suspend fun invoke(
        method: Int,
        payload: ByteBuffer,
    ): ByteArray {
        val supported = eligible && !runtimeUnavailable
        if (method == AVAILABILITY) {
            return status(
                when {
                    !supported -> 0
                    store.installed() -> 2
                    else -> 1
                },
            )
        }
        if (!supported) return status(UNSUPPORTED)
        if (!operation.tryLock()) throw PluginException(PluginException.BUSY)

        active = currentCoroutineContext()[Job]
        try {
            return when (method) {
                INSTALL -> install()
                SUGGEST -> suggest(payload)
                else -> throw PluginException(PluginException.UNAVAILABLE)
            }
        } finally {
            active = null
            operation.unlock()
        }
    }

    /** Starts the system picker only on request and copies the local document on a worker. */
    private suspend fun install(): ByteArray {
        if (store.installed()) return status(ModelStore.OK)

        val host = picker ?: return status(UNSUPPORTED)
        val result =
            host.launchPluginActivity(
                Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
                    type = "*/*"
                    addCategory(Intent.CATEGORY_OPENABLE)
                    putExtra(Intent.EXTRA_LOCAL_ONLY, true)
                    addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                },
            )
        if (result.resultCode == Activity.RESULT_CANCELED) throw PluginException(PluginException.CANCELLED)
        if (result.resultCode != Activity.RESULT_OK) throw PluginException(PluginException.NATIVE)

        val uri = result.data?.data ?: throw PluginException(PluginException.NATIVE)
        return try {
            status(withContext(Dispatchers.IO) { store.import(uri) })
        } catch (error: SecurityException) {
            throw PluginException(PluginException.PERMISSION_DENIED, error)
        }
    }

    /** Decodes an orientation-correct receipt and runs a fresh, bounded vision conversation. */
    private suspend fun suggest(payload: ByteBuffer): ByteArray {
        if (!store.installed()) return status(MODEL_ABSENT)
        if (payload.remaining() > MAX_IMAGE_BYTES) throw PluginException(PluginException.TOO_LARGE)

        return try {
            withContext(Dispatchers.IO) {
                val image = prepareImage(payload)
                val start = SystemClock.elapsedRealtime()
                val output = infer(image)
                val elapsed = SystemClock.elapsedRealtime() - start
                status(OK) + ReceiptOutput.validate(output, elapsed)
            }
        } catch (_: LinkageError) {
            runtimeUnavailable = true
            status(UNSUPPORTED)
        }
    }

    /** Caps decoded pixels and gives LiteRT-LM a JPEG even when the input was a PNG. */
    @android.annotation.TargetApi(Build.VERSION_CODES.P)
    private fun prepareImage(payload: ByteBuffer): ByteArray {
        val bitmap =
            try {
                ImageDecoder.decodeBitmap(ImageDecoder.createSource(payload)) { decoder, info, _ ->
                    if (info.mimeType != "image/jpeg" && info.mimeType != "image/png") {
                        throw PluginException(PluginException.INVALID_ARGUMENT)
                    }

                    val size = info.size
                    val scale = maxOf(size.width, size.height).toDouble() / MAX_IMAGE_SIDE
                    if (scale > 1.0) {
                        decoder.setTargetSize(
                            (size.width / scale).toInt().coerceAtLeast(1),
                            (size.height / scale).toInt().coerceAtLeast(1),
                        )
                    }
                    decoder.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
                    decoder.isMutableRequired = true
                }
            } catch (error: ImageDecoder.DecodeException) {
                throw PluginException(PluginException.INVALID_ARGUMENT, error)
            } catch (error: IllegalArgumentException) {
                throw PluginException(PluginException.INVALID_ARGUMENT, error)
            }

        try {
            if (bitmap.hasAlpha()) {
                Canvas(bitmap).drawColor(Color.WHITE, android.graphics.PorterDuff.Mode.DST_OVER)
            }
            val encoded = ByteArrayOutputStream()
            if (!bitmap.compress(Bitmap.CompressFormat.JPEG, 90, encoded)) {
                throw PluginException(PluginException.INVALID_ARGUMENT)
            }
            return encoded.toByteArray()
        } finally {
            bitmap.recycle()
        }
    }

    /** Keeps native work off the UI thread and cancels the SDK operation before closing it. */
    private suspend fun infer(image: ByteArray): String {
        val engine =
            Engine(
                EngineConfig(
                    modelPath = store.file.path,
                    backend = Backend.CPU(threadCount = 4),
                    visionBackend = Backend.CPU(),
                    maxNumTokens = 2048,
                    maxNumImages = 1,
                    cacheDir = app.cacheDir.path,
                ),
            )
        Engine.setNativeMinLogSeverity(LogSeverity.ERROR)
        engine.initialize()

        return engine.use {
            currentCoroutineContext().ensureActive()
            val config =
                ConversationConfig(
                    automaticToolCalling = false,
                    samplerConfig = SamplerConfig(topK = 1, topP = 1.0, temperature = 0.0),
                    maxOutputToken = 384,
                    thinkingConfig = ThinkingConfig(enableThinking = false),
                )
            engine.createConversation(config).use { conversation ->
                val message = Contents.of(Content.ImageBytes(image), Content.Text(ReceiptOutput.PROMPT))
                val output = StringBuilder()

                try {
                    conversation.sendMessageAsync(message).collect { reply ->
                        for (part in reply.contents.contents) {
                            if (part is Content.Text) output.append(part.text)
                        }
                    }
                } catch (error: CancellationException) {
                    conversation.cancelProcess()
                    throw error
                }
                output.toString()
            }
        }
    }

    private companion object {
        const val AVAILABILITY = 0
        const val INSTALL = 1
        const val SUGGEST = 2
        const val OK = 0
        const val UNSUPPORTED = 1
        const val MODEL_ABSENT = 2
        const val MAX_IMAGE_BYTES = 8 * 1024 * 1024
        const val MAX_IMAGE_SIDE = 2048
        val operation = Mutex()

        fun status(code: Int) = byteArrayOf(code.toByte())
    }
}
