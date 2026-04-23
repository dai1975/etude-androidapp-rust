package com.example.method4

import android.app.Service
import android.app.Notification
import androidx.core.app.NotificationCompat
import android.content.Context
import android.content.Intent

import android.media.projection.MediaProjection
import android.media.projection.MediaProjectionManager

import android.hardware.display.VirtualDisplay
import android.hardware.display.DisplayManager

import android.media.MediaCodec
import android.media.MediaCodecInfo
import android.media.MediaFormat

import android.view.Surface

class CaptureService : Service() {
    companion object {
        init {
            System.loadLibrary("main")
        }
    }

    private var mediaProjection: MediaProjection? = null
    private var encoder: MediaCodec? = null

    // Rust側の関数宣言 (JNI)
    // Rust側で `#[no_mangle] pub extern "C" fn Java_com_example_method4_CaptureService_sendToRust(...)` を定義
    private external fun sendToRust(data: ByteArray)

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent == null) {
            stopSelf()
            return START_NOT_STICKY
        }
        val resultCode = intent.getIntExtra("RESULT_CODE", -1)
        val data = intent.getParcelableExtra<Intent>("DATA")!!

        // 1. 通知を出してフォアグラウンド化 (Android 10+ 必須)
        startForeground(1, createNotification())

        // 2. MediaProjection の取得
        val manager = getSystemService(MEDIA_PROJECTION_SERVICE) as MediaProjectionManager
        mediaProjection = manager.getMediaProjection(resultCode, data)

        // 3. MediaCodec (H.264) のセットアップ
        setupEncoder()

        return START_STICKY
    }

    private fun setupEncoder() {
        val format = MediaFormat.createVideoFormat(MediaFormat.MIMETYPE_VIDEO_AVC, 1280, 720).apply {
            setInteger(MediaFormat.KEY_COLOR_FORMAT, MediaCodecInfo.CodecCapabilities.COLOR_FormatSurface)
            setInteger(MediaFormat.KEY_BIT_RATE, 2000000) // 2Mbps
            setInteger(MediaFormat.KEY_FRAME_RATE, 30)
            setInteger(MediaFormat.KEY_I_FRAME_INTERVAL, 2) // 2秒ごとにキーフレーム
        }

        encoder = MediaCodec.createEncoderByType(MediaFormat.MIMETYPE_VIDEO_AVC)
        encoder?.configure(format, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE)

        // Android 14 (API 34) 以降では、キャプチャ開始（VirtualDisplay作成）前に Callback の登録が必須です
        mediaProjection?.registerCallback(object : MediaProjection.Callback() {
            override fun onStop() {
                super.onStop()
                // キャプチャが停止された時の処理（必要に応じてリソース解放などを行う）
            }
        }, android.os.Handler(android.os.Looper.getMainLooper()))

        // 入力用Surfaceを作成し、VirtualDisplayに紐付け（これが一番低負荷）
        val inputSurface = encoder?.createInputSurface()
        mediaProjection?.createVirtualDisplay("ScreenCapture", 1280, 720, 160, 0, inputSurface, null, null)

        encoder?.setCallback(object : MediaCodec.Callback() {
            override fun onOutputBufferAvailable(codec: MediaCodec, index: Int, info: MediaCodec.BufferInfo) {
                val buffer = codec.getOutputBuffer(index) ?: return
                val bytes = ByteArray(info.size)
                buffer.get(bytes)

                sendToRust(bytes)

                codec.releaseOutputBuffer(index, false)
            }
            // 他のコールバック（onError等）は省略
            override fun onInputBufferAvailable(codec: MediaCodec, index: Int) {}
            override fun onOutputFormatChanged(codec: MediaCodec, format: MediaFormat) {}
            override fun onError(codec: MediaCodec, e: MediaCodec.CodecException) {}
        })

        encoder?.start()
    }

    private fun createNotification(): Notification {
        val channelId = "service_channel"
        // Android 8.0 (API 26) 以上では NotificationChannel が必須です
        if (android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.O) {
            val channel = android.app.NotificationChannel(
                channelId,
                "Screen Capture Service",
                android.app.NotificationManager.IMPORTANCE_LOW
            )
            val manager = getSystemService(Context.NOTIFICATION_SERVICE) as android.app.NotificationManager
            manager.createNotificationChannel(channel)
        }

        return NotificationCompat.Builder(this, channelId)
            .setContentTitle("Service Running")
            .setContentText("Screen capture in progress...")
            .setSmallIcon(android.R.drawable.ic_menu_camera) // 必須。標準アイコンで代用。
            .build()
    }
    override fun onBind(intent: Intent?) = null
}
