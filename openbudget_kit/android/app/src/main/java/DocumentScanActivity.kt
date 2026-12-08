package com.openbudget.app

import android.content.Intent
import android.net.Uri
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.result.IntentSenderRequest
import androidx.activity.result.contract.ActivityResultContracts.StartIntentSenderForResult
import com.google.mlkit.vision.documentscanner.GmsDocumentScannerOptions
import com.google.mlkit.vision.documentscanner.GmsDocumentScanning
import com.google.mlkit.vision.documentscanner.GmsDocumentScanningResult
import dev.leptoskit.bridge.PluginException

/**
 * Opens Google's document scanner and hands back the page images it wrote.
 *
 * The scanner starts from an `IntentSender`, which the bridge's activity host
 * cannot launch, so this invisible activity launches it and replies with the
 * pages' file addresses. The scanner finds the page edges, straightens each
 * page, and lets the person add, retake, reorder and import pages itself.
 */
class DocumentScanActivity : ComponentActivity() {
    private val scanner =
        registerForActivityResult(StartIntentSenderForResult()) { result ->
            if (result.resultCode != RESULT_OK) {
                finish()
                return@registerForActivityResult
            }
            val pages =
                GmsDocumentScanningResult
                    .fromActivityResultIntent(result.data)
                    ?.pages
                    ?.map { it.imageUri }
                    .orEmpty()
            if (pages.isEmpty()) {
                finish()
                return@registerForActivityResult
            }
            setResult(RESULT_OK, Intent().putParcelableArrayListExtra(EXTRA_PAGES, ArrayList<Uri>(pages)))
            finish()
        }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setResult(RESULT_CANCELED)
        // After a configuration change the scanner is already open.
        if (savedInstanceState != null) return
        val options =
            GmsDocumentScannerOptions
                .Builder()
                .setGalleryImportAllowed(true)
                .setPageLimit(MAX_PAGES)
                .setResultFormats(GmsDocumentScannerOptions.RESULT_FORMAT_JPEG)
                .setScannerMode(GmsDocumentScannerOptions.SCANNER_MODE_FULL)
                .build()
        GmsDocumentScanning
            .getClient(options)
            .getStartScanIntent(this)
            .addOnSuccessListener { sender ->
                if (!isFinishing) scanner.launch(IntentSenderRequest.Builder(sender).build())
            }.addOnFailureListener {
                // Too little memory, no Google Play services, or the scanner
                // module could not be fetched: the app takes one photo instead.
                setResult(RESULT_FIRST_USER, Intent().putExtra(EXTRA_FAILURE, PluginException.UNAVAILABLE))
                finish()
            }
    }

    companion object {
        const val EXTRA_PAGES = "document-scan-pages"
        const val EXTRA_FAILURE = "document-scan-failure"

        /** The most pages one scan keeps, as in the app's `openbudget_scan::MAX_PAGES`. */
        const val MAX_PAGES = 40
    }
}
