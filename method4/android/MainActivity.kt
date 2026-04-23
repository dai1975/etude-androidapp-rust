package dev.dioxus.main
//package com.example.method4
import androidx.appcompat.app.AppCompatActivity
import android.os.Bundle
import android.content.Intent
import android.content.Context
import android.media.projection.MediaProjectionManager
import com.example.method4.BuildConfig
import com.example.method4.CaptureService

typealias BuildConfig = BuildConfig

class MainActivity : WryActivity() {
    companion object {
        init {
//            System.loadLibrary("method4")
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
    }

    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)

        if (requestCode == 1000 && resultCode == RESULT_OK && data != null) {
            // 許可が取れたので、Serviceを起動して実際の処理へ
            val serviceIntent = Intent(this, CaptureService::class.java).apply {
                putExtra("RESULT_CODE", resultCode)
                putExtra("DATA", data)
            }
            startForegroundService(serviceIntent)
        }
    }
}
