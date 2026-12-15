package com.openbudget.app

import android.content.Context
import android.content.ContextWrapper
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import dev.leptoskit.plugins.gemma.GemmaPlugin
import dev.leptoskit.plugins.gemma.ReceiptOutput
import kotlinx.coroutines.runBlocking
import org.json.JSONObject
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File
import java.nio.ByteBuffer
import java.nio.file.Files

@RunWith(AndroidJUnit4::class)
class GemmaPluginTest {
    private val context = InstrumentationRegistry.getInstrumentation().targetContext

    @Test
    fun eligibleAndroidReportsMissingWeightsWithoutRunningInference() =
        runBlocking {
            val empty = Files.createTempDirectory(context.cacheDir.toPath(), "gemma-empty-").toFile()
            try {
                val isolated =
                    object : ContextWrapper(context) {
                        override fun getApplicationContext(): Context = this

                        override fun getNoBackupFilesDir(): File = empty
                    }
                val plugin = GemmaPlugin(isolated)
                val capability = plugin.invoke(0, ByteBuffer.allocate(0))
                assumeTrue("This Android device is eligible for Gemma", capability.contentEquals(byteArrayOf(1)))
                assertArrayEquals(byteArrayOf(2), plugin.invoke(2, ByteBuffer.allocate(0)))
            } finally {
                empty.deleteRecursively()
            }
        }

    @Test
    fun ambiguousOrInconsistentMoneyStaysUnknown() {
        val ambiguous =
            validate(
                """{"merchant":"PAPER KITE CAFE","total_line":"TOTAL PAID $24.00","currency_token":"$"}""",
            )
        assertEquals("PAPER KITE CAFE", ambiguous.getString("merchant"))
        assertTrue(ambiguous.isNull("currency_code"))
        assertTrue(ambiguous.isNull("total_minor"))

        val inconsistent =
            validate(
                """{"total_line":"TOTAL PAID 24.00 GBP","subtotal_line":"SUBTOTAL 20.00 GBP","tax_line":"VAT 5.00 GBP"}""",
            )
        assertEquals("GBP", inconsistent.getString("currency_code"))
        assertTrue(inconsistent.isNull("total_minor"))

        val consistent =
            validate(
                """{"total_line":"TOTAL PAID EUR 1.234,56","subtotal_line":"SUBTOTAL 1.000,00","tax_line":"VAT 234,56"}""",
            )
        assertEquals("EUR", consistent.getString("currency_code"))
        assertEquals(123_456L, consistent.getLong("total_minor"))
    }

    @Test
    fun readsSyntheticReceiptWithLocallyProvisionedModel() =
        runBlocking<Unit> {
            val fixture = File(context.cacheDir, "gemma-synthetic-receipt.jpg")
            val plugin = GemmaPlugin(context)
            assumeTrue("The synthetic fixture was provisioned for this run", fixture.isFile)
            assumeTrue("The model was imported for this run", plugin.invoke(0, ByteBuffer.allocate(0)).contentEquals(byteArrayOf(2)))

            val response = plugin.invoke(2, ByteBuffer.wrap(fixture.readBytes()))
            assertEquals(0, response[0].toInt())
            val suggestion = JSONObject(response.decodeToString(startIndex = 1))
            assertEquals("PAPER KITE CAFE", suggestion.getString("merchant"))
            assertEquals("GBP", suggestion.getString("currency_code"))
            assertEquals(2400L, suggestion.getLong("total_minor"))
            android.util.Log.i("GemmaPluginTest", "Synthetic receipt inference: ${suggestion.getLong("inference_ms")} ms")
        }

    private fun validate(output: String): JSONObject = JSONObject(ReceiptOutput.validate(output, 0).decodeToString())
}
