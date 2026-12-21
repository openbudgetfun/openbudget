package com.openbudget.app

import android.content.Intent
import dev.leptoskit.bridge.NativePlugin
import dev.leptoskit.bridge.PluginException
import kotlinx.coroutines.CompletableDeferred
import java.io.ByteArrayOutputStream
import java.nio.ByteBuffer
import java.nio.ByteOrder

/**
 * Links Android opens the app with: `openbudget:` links and, once the web
 * domains are verified for a signed build, the app's own https pages.
 * LeptosKit's deep-link plugin has no Android side, so this answers its wire
 * format: method 0 drains the queue, 1 lists the scheme, and 2 answers once a
 * link is queued, so a link that arrives while the app is open is read at
 * once. The guest decides which links open anything. Nothing here logs a
 * link: an invite link carries its token.
 */
class DeepLinkPlugin : NativePlugin {
    override val name = "deep-link"
    override val methods = intArrayOf(0, 1, 2)

    override suspend fun invoke(
        method: Int,
        payload: ByteBuffer,
    ): ByteArray {
        if (payload.hasRemaining()) throw PluginException(PluginException.INVALID_ARGUMENT)
        return when (method) {
            0 -> {
                drain()
            }

            1 -> {
                encode {
                    u32(1)
                    link(SCHEME.toByteArray())
                }
            }

            2 -> {
                waitForLink()
            }

            else -> {
                throw PluginException(PluginException.UNAVAILABLE)
            }
        }
    }

    private suspend fun waitForLink(): ByteArray {
        val waiter =
            synchronized(lock) {
                if (queued.isNotEmpty()) return ByteArray(0)
                // A reloaded guest asks again: the older request is let go.
                waiting?.cancel()
                CompletableDeferred<Unit>().also { waiting = it }
            }
        waiter.await()
        return ByteArray(0)
    }

    private fun drain(): ByteArray {
        val (lostNow, links) =
            synchronized(lock) {
                val taken = lost to queued.toList()
                queued.clear()
                lost = 0
                taken
            }
        return encode {
            u32((lostNow ushr 32).toInt())
            u32(lostNow.toInt())
            u32(links.size)
            for (link in links) {
                val activation = ByteArrayOutputStream()
                activation.u32(1)
                activation.link(link.toByteArray())
                link(activation.toByteArray())
            }
        }
    }

    companion object {
        private const val SCHEME = "openbudget"

        /** The bounds LeptosKit's own queue keeps. */
        private const val MAX_QUEUED = 64
        private const val MAX_BYTES = 8192

        private val lock = Any()
        private val queued = ArrayDeque<String>()
        private var lost = 0L
        private var waiting: CompletableDeferred<Unit>? = null

        /**
         * Queues the link a VIEW intent carries. Anything but the app's scheme
         * or an https page is dropped here; the rest is checked by the guest.
         */
        fun note(intent: Intent?) {
            if (intent?.action != Intent.ACTION_VIEW) return
            // Opening the app again from Recents replays the intent it first
            // started with; that link was already followed.
            if (intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0) return
            val link = intent.dataString ?: return
            val scheme = intent.data?.scheme?.lowercase() ?: return
            if (scheme != SCHEME && scheme != "https") return
            if (link.isEmpty() || link.toByteArray().size > MAX_BYTES) return
            val waiter =
                synchronized(lock) {
                    queued.addLast(link)
                    if (queued.size > MAX_QUEUED) {
                        queued.removeFirst()
                        lost += 1
                    }
                    waiting.also { waiting = null }
                }
            waiter?.complete(Unit)
        }

        private inline fun encode(write: ByteArrayOutputStream.() -> Unit): ByteArray = ByteArrayOutputStream().apply(write).toByteArray()

        private fun ByteArrayOutputStream.u32(value: Int) {
            write(
                ByteBuffer
                    .allocate(4)
                    .order(ByteOrder.LITTLE_ENDIAN)
                    .putInt(value)
                    .array(),
            )
        }

        /** Length-prefixed bytes, as the bridge codec writes them. */
        private fun ByteArrayOutputStream.link(bytes: ByteArray) {
            u32(bytes.size)
            write(bytes)
        }
    }
}
