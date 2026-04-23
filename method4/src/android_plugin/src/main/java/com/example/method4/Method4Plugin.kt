package com.example.method4

import android.Manifest
import android.app.Activity
import android.content.Context
import androidx.core.content.ContextCompat
import android.media.projection.MediaProjectionManager

class Method4Plugin(private val activity: Activity) {
  fun startCaptureRequest() {
      val projectionManager = activity.getSystemService(Context.MEDIA_PROJECTION_SERVICE) as MediaProjectionManager
      val intent = projectionManager.createScreenCaptureIntent()
      activity.startActivityForResult(intent, 1000)
  }
}
