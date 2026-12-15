package com.openbudget.app

import android.content.Intent
import android.content.res.Configuration
import android.os.Bundle
import android.os.SystemClock
import android.util.Size
import android.view.Surface
import androidx.activity.ComponentActivity
import androidx.activity.OnBackPressedCallback
import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.ImageCapture
import androidx.camera.core.ImageCaptureException
import androidx.camera.core.ImageProxy
import androidx.camera.core.Preview
import androidx.camera.core.resolutionselector.ResolutionSelector
import androidx.camera.core.resolutionselector.ResolutionStrategy
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.view.PreviewView
import androidx.core.content.ContextCompat
import dev.leptoskit.bridge.PluginException
import java.util.concurrent.ExecutionException
import java.util.concurrent.Executors

/** One camera session, owned by the explicitly opened scanner screen. */
class ReceiptScanActivity : ComponentActivity() {
    private val worker = Executors.newSingleThreadExecutor()
    private val detector = ReceiptDocumentDetector()
    private val images = ReceiptScanImages(detector)
    private val gate = ReceiptScanGate()

    @Volatile private var acceptingFrames = false

    private var session: ReceiptScanSession? = null
    private var provider: ProcessCameraProvider? = null
    private var preview: Preview? = null
    private var analysis: ImageAnalysis? = null
    private var still: ImageCapture? = null
    private var cameraStopped = false
    private var lastFrameAt = -FRAME_INTERVAL_MS
    private var showRetryUntil = 0L
    private val cameraTimeout = Runnable { if (!gate.ready) complete(PluginException.UNAVAILABLE) }
    private lateinit var screen: ReceiptScanScreen

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        session = ReceiptScanSession.attach(intent.getStringExtra(EXTRA_SESSION)) { complete() }
        if (session == null) {
            finish()
            return
        }
        setResult(RESULT_CANCELED)
        screen = ReceiptScanScreen(this, close = { complete() }, shutter = { capture(automatic = false) })
        setContentView(screen)
        onBackPressedDispatcher.addCallback(
            this,
            object : OnBackPressedCallback(true) {
                override fun handleOnBackPressed() = complete()
            },
        )

        val future = ProcessCameraProvider.getInstance(this)
        future.addListener(
            {
                if (!isFinishing && !cameraStopped) {
                    try {
                        bindCamera(future.get())
                    } catch (_: SecurityException) {
                        complete(PluginException.PERMISSION_DENIED)
                    } catch (_: ExecutionException) {
                        complete(PluginException.UNAVAILABLE)
                    }
                }
            },
            ContextCompat.getMainExecutor(this),
        )
        screen.postDelayed(cameraTimeout, 8000)
    }

    private fun bindCamera(cameraProvider: ProcessCameraProvider) {
        provider = cameraProvider
        val rotation = screen.preview.display?.rotation ?: Surface.ROTATION_0
        val livePreview = Preview.Builder().setTargetRotation(rotation).build()
        val capture =
            ImageCapture
                .Builder()
                .setTargetRotation(rotation)
                .setCaptureMode(ImageCapture.CAPTURE_MODE_MINIMIZE_LATENCY)
                .setResolutionSelector(resolution(Size(2560, 1920)))
                .build()
        val analyzer =
            ImageAnalysis
                .Builder()
                .setTargetRotation(rotation)
                .setBackpressureStrategy(ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST)
                .setResolutionSelector(resolution(Size(960, 720)))
                .build()
        preview = livePreview
        still = capture
        analysis = analyzer
        livePreview.surfaceProvider = screen.preview.surfaceProvider
        try {
            cameraProvider.bindToLifecycle(this, CameraSelector.DEFAULT_BACK_CAMERA, livePreview, capture, analyzer)
            analyzer.setAnalyzer(worker, ::analyze)
        } catch (_: IllegalArgumentException) {
            // Older camera HALs can reject the three-stream configuration.
            cameraProvider.unbind(livePreview, capture, analyzer)
            analysis = null
            try {
                cameraProvider.bindToLifecycle(this, CameraSelector.DEFAULT_BACK_CAMERA, livePreview, capture)
            } catch (_: IllegalArgumentException) {
                complete(PluginException.UNAVAILABLE)
                return
            }
        }
        screen.preview.previewStreamState.observe(this) { state ->
            if (state == PreviewView.StreamState.STREAMING && !cameraStopped) {
                screen.removeCallbacks(cameraTimeout)
                gate.enable()
                if (gate.ready) {
                    acceptingFrames = true
                    screen.setCameraReady()
                }
            }
        }
    }

    private fun resolution(size: Size): ResolutionSelector =
        ResolutionSelector
            .Builder()
            .setResolutionStrategy(ResolutionStrategy(size, ResolutionStrategy.FALLBACK_RULE_CLOSEST_LOWER_THEN_HIGHER))
            .build()

    private fun analyze(frame: ImageProxy) {
        val frameAt = SystemClock.elapsedRealtime()
        val luma =
            frame.use {
                if (!acceptingFrames || frameAt - lastFrameAt < FRAME_INTERVAL_MS) return
                lastFrameAt = frameAt
                it.scanLuma(960)
            }
        val qr = ScanQr.decode(luma)
        val document = detector.detect(luma.shrink(256), qr.mapNotNull { it.area })
        runOnUiThread {
            val now = SystemClock.elapsedRealtime()
            if (!gate.ready || cameraStopped || now - frameAt > 400) return@runOnUiThread
            if (gate.observe(document, frameAt, now)) {
                capture(automatic = true)
            } else if (now >= showRetryUntil) {
                screen.showObservation(document, qr.isNotEmpty())
            }
        }
    }

    private fun capture(automatic: Boolean) {
        val camera = still ?: return
        if (!gate.start()) return
        acceptingFrames = false
        camera.targetRotation = screen.preview.display?.rotation ?: Surface.ROTATION_0
        screen.setCapturing()
        camera.takePicture(
            ContextCompat.getMainExecutor(this),
            object : ImageCapture.OnImageCapturedCallback() {
                override fun onCaptureSuccess(image: ImageProxy) {
                    if (cameraStopped || isFinishing) {
                        image.close()
                        return
                    }
                    worker.execute {
                        val result =
                            image.use {
                                if (worker.isShutdown) return@execute
                                images.capture(it, automatic)
                            }
                        runOnUiThread { deliver(result) }
                    }
                }

                override fun onError(exception: ImageCaptureException) {
                    if (!cameraStopped && !isFinishing) retry()
                }
            },
        )
    }

    private fun deliver(result: ReceiptCapture) {
        if (cameraStopped || isFinishing) return
        when (result) {
            is ReceiptCapture.Ready -> {
                if (session?.complete(result.scan) == true) {
                    setResult(RESULT_OK)
                    stopCamera()
                    finish()
                } else {
                    complete()
                }
            }

            ReceiptCapture.TryAgain -> {
                retry()
            }

            ReceiptCapture.TooLarge -> {
                complete(PluginException.TOO_LARGE)
            }
        }
    }

    private fun retry() {
        gate.retry()
        acceptingFrames = true
        showRetryUntil = SystemClock.elapsedRealtime() + 1500
        screen.showRetry()
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        if (!::screen.isInitialized) return
        val rotation = screen.preview.display?.rotation ?: Surface.ROTATION_0
        preview?.targetRotation = rotation
        analysis?.targetRotation = rotation
        still?.targetRotation = rotation
    }

    override fun onStop() {
        super.onStop()
        if (!isFinishing) complete()
    }

    override fun onDestroy() {
        stopCamera()
        session?.detach()
        session = null
        super.onDestroy()
    }

    private fun complete(error: Int? = null) {
        if (isFinishing) return
        if (error != null) setResult(RESULT_FIRST_USER, Intent().putExtra(EXTRA_FAILURE, error))
        stopCamera()
        finish()
    }

    private fun stopCamera() {
        if (cameraStopped) return
        cameraStopped = true
        acceptingFrames = false
        gate.close()
        if (::screen.isInitialized) screen.removeCallbacks(cameraTimeout)
        analysis?.clearAnalyzer()
        provider?.unbind(*listOfNotNull(preview, analysis, still).toTypedArray())
        provider = null
        preview = null
        analysis = null
        still = null
        worker.shutdown()
    }

    companion object {
        const val EXTRA_SESSION = "receipt-scan-session"
        const val EXTRA_FAILURE = "receipt-scan-failure"
        private const val FRAME_INTERVAL_MS = 170L
    }
}
