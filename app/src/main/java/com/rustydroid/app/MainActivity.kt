package com.rustydroid.app

import android.app.Activity
import android.os.Bundle
import android.view.Gravity
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView

class MainActivity : Activity() {

    private external fun nativeStatus(): String

    companion object {
        init {
            System.loadLibrary("rustdroid_android")
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        val content = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(28, 36, 28, 28)
            setBackgroundColor(0xFF10131A.toInt())
        }

        val title = TextView(this).apply {
            text = "RustDroid"
            textSize = 30f
            setTextColor(0xFFFFFFFF.toInt())
            gravity = Gravity.START
        }

        val subtitle = TextView(this).apply {
            text = "ARM64 iOS compatibility research"
            textSize = 15f
            setTextColor(0xFFB8C3D9.toInt())
            setPadding(0, 8, 0, 28)
        }

        val status = TextView(this).apply {
            text = "APP STATUS\nAndroid shell initialized\n\n" +
                "DEVICE ABI\n" +
                android.os.Build.SUPPORTED_ABIS.joinToString() +
                "\n\nRUST JNI STATUS\n" +
                nativeStatus() +
                "\n\nThis build does not boot iOS yet."

            textSize = 16f
            setTextColor(0xFFE5EAF4.toInt())
            setLineSpacing(8f, 1f)
        }

        content.addView(title)
        content.addView(subtitle)
        content.addView(status)

        setContentView(ScrollView(this).apply {
            addView(content)
        })
    }
}
