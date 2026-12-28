package com.rustydroid.app

import android.app.Activity
import android.app.ActivityManager
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.os.Build
import android.os.Environment
import android.os.StatFs
import android.provider.OpenableColumns
import android.view.Gravity
import android.view.View
import android.widget.Button
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import java.io.File
import java.io.FileOutputStream

class MainActivity : Activity() {

    private external fun nativeStatus(): String
    private external fun inspectIpsw(path: String): String

    companion object {
        private const val PICK_IPSW = 1001

        init {
            System.loadLibrary("rustdroid_android")
        }
    }

    private lateinit var content: LinearLayout
    private lateinit var page: LinearLayout

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        content = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(24, 30, 24, 30)
            setBackgroundColor(0xFF10131A.toInt())
        }

        val title = TextView(this).apply {
            text = "RustDroid"
            textSize = 30f
            setTextColor(0xFFFFFFFF.toInt())
        }

        val subtitle = TextView(this).apply {
            text = "ARM64 iOS Compatibility Project"
            textSize = 14f
            setTextColor(0xFF9EABC2.toInt())
            setPadding(0, 6, 0, 22)
        }

        content.addView(title)
        content.addView(subtitle)

        val navigation = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
        }

        navigation.addView(navButton("Device", ::showDevice))
        navigation.addView(navButton("Firmware", ::showFirmware))
        navigation.addView(navButton("Storage", ::showStorage))

        content.addView(navigation)

        page = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(0, 24, 0, 0)
        }
        content.addView(page)

        setContentView(ScrollView(this).apply {
            addView(content)
        })

        showDevice()
    }

    private fun navButton(label: String, action: () -> Unit): Button {
        return Button(this).apply {
            text = label
            textSize = 12f
            setOnClickListener { action() }
        }
    }

    private fun heading(text: String) {
        page.addView(TextView(this).apply {
            this.text = text
            textSize = 21f
            setTextColor(0xFFFFFFFF.toInt())
            setPadding(0, 0, 0, 14)
        })
    }

    private fun body(text: String) {
        page.addView(TextView(this).apply {
            this.text = text
            textSize = 14f
            setTextColor(0xFFDCE3EF.toInt())
            setLineSpacing(7f, 1f)
            setPadding(0, 0, 0, 18)
        })
    }

    private fun actionButton(label: String, action: () -> Unit) {
        page.addView(Button(this).apply {
            text = label
            setOnClickListener { action() }
        })
    }

    private fun showDevice() {
        page.removeAllViews()
        heading("Device Information")

        val memory = getSystemService(ACTIVITY_SERVICE) as ActivityManager
        val memoryInfo = ActivityManager.MemoryInfo()
        memory.getMemoryInfo(memoryInfo)

        val soc = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            "${Build.SOC_MANUFACTURER} ${Build.SOC_MODEL}"
        } else {
            Build.HARDWARE
        }

        body(
            "DEVICE\n${Build.MANUFACTURER} ${Build.MODEL}\n\n" +
            "SOC / HARDWARE\n$soc\n\n" +
            "ANDROID VERSION\n${Build.VERSION.RELEASE}\n\n" +
            "ANDROID SDK\n${Build.VERSION.SDK_INT}\n\n" +
            "SUPPORTED ABI\n${Build.SUPPORTED_ABIS.joinToString()}\n\n" +
            "TOTAL RAM\n${formatBytes(memoryInfo.totalMem)}\n\n" +
            "AVAILABLE RAM\n${formatBytes(memoryInfo.availMem)}\n\n" +
            "RUST NATIVE STATUS\n${nativeStatus()}"
        )
    }

    private fun showFirmware() {
        page.removeAllViews()
        heading("Firmware Manager")

        body(
            "Pilih file IPSW untuk membaca informasi firmware.\n\n" +
            "Pemeriksaan dilakukan oleh library Rust melalui JNI."
        )

        actionButton("Select IPSW File") {
            val intent = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
                addCategory(Intent.CATEGORY_OPENABLE)
                type = "*/*"
            }
            startActivityForResult(intent, PICK_IPSW)
        }
    }

    private fun showStorage() {
        page.removeAllViews()
        heading("Storage Manager")

        val stats = StatFs(Environment.getDataDirectory().path)
        val total = stats.totalBytes
        val available = stats.availableBytes
        val used = total - available

        body(
            "DEVICE STORAGE\n\n" +
            "Total: ${formatBytes(total)}\n\n" +
            "Used: ${formatBytes(used)}\n\n" +
            "Available: ${formatBytes(available)}\n\n" +
            "APP STORAGE\n\n" +
            "Files: ${filesDir.absolutePath}\n\n" +
            "Cache: ${cacheDir.absolutePath}\n\n" +
            "Firmware temporary files are stored in app cache."
        )
    }

    @Deprecated("Legacy document picker callback")
    override fun onActivityResult(
        requestCode: Int,
        resultCode: Int,
        data: Intent?
    ) {
        super.onActivityResult(requestCode, resultCode, data)

        if (requestCode == PICK_IPSW && resultCode == RESULT_OK) {
            val uri: Uri = data?.data ?: return
            inspectSelectedIpsw(uri)
        }
    }

    private fun inspectSelectedIpsw(uri: Uri) {
        page.removeAllViews()
        heading("Firmware Manager")
        body("Preparing firmware inspection...")

        Thread {
            var temporaryFile: File? = null

            try {
                var fileName = "selected-firmware.ipsw"
                var fileSize: Long? = null

                contentResolver.query(
                    uri,
                    arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE),
                    null,
                    null,
                    null
                )?.use { cursor ->
                    if (cursor.moveToFirst()) {
                        val nameIndex = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME)
                        val sizeIndex = cursor.getColumnIndex(OpenableColumns.SIZE)

                        if (nameIndex >= 0) {
                            fileName = cursor.getString(nameIndex) ?: fileName
                        }
                        if (sizeIndex >= 0 && !cursor.isNull(sizeIndex)) {
                            fileSize = cursor.getLong(sizeIndex)
                        }
                    }
                }

                val available = StatFs(cacheDir.absolutePath).availableBytes

                if (fileSize != null && fileSize!! > available) {
                    throw IllegalStateException("Not enough free storage for temporary inspection.")
                }

                temporaryFile = File(cacheDir, "rustdroid-inspection.ipsw")

                contentResolver.openInputStream(uri)?.use { input ->
                    FileOutputStream(temporaryFile).use { output ->
                        input.copyTo(output)
                    }
                } ?: throw IllegalStateException("Cannot open selected file.")

                val result = inspectIpsw(temporaryFile.absolutePath)

                runOnUiThread {
                    page.removeAllViews()
                    heading("Firmware Inspection")
                    body(
                        "FILE\n$fileName\n\n" +
                        "FILE SIZE\n${fileSize?.let { formatBytes(it) } ?: "Unknown"}\n\n" +
                        "INSPECTION RESULT\n$result"
                    )
                    actionButton("Back to Firmware Manager", ::showFirmware)
                }

            } catch (error: Exception) {
                runOnUiThread {
                    page.removeAllViews()
                    heading("Inspection Failed")
                    body(error.message ?: "Unknown error")
                    actionButton("Try Again", ::showFirmware)
                }
            } finally {
                temporaryFile?.delete()
            }
        }.start()
    }

    private fun formatBytes(bytes: Long): String {
        if (bytes < 1024) return "$bytes B"

        val units = arrayOf("KB", "MB", "GB", "TB")
        var value = bytes.toDouble()
        var index = -1

        do {
            value /= 1024.0
            index++
        } while (value >= 1024 && index < units.lastIndex)

        return String.format("%.2f %s", value, units[index])
    }
}
