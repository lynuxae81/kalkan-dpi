package io.kalkan.dpi.core

import android.net.VpnService

/**
 * Thin Kotlin facade over `libkalkan.so` (Rust `dpi-android-jni`).
 * All JSON schemas are defined by the Rust `dpi-core::config` module.
 */
object NativeCore {
    init {
        System.loadLibrary("kalkan")
    }

    /** Starts the tunnel; takes ownership of [tunFd]. Returns a handle, or 0 (see [lastError]). */
    @JvmStatic external fun nativeStart(tunFd: Int, configJson: String, vpnService: VpnService?): Long
    @JvmStatic external fun nativeStop(handle: Long)
    @JvmStatic external fun nativeIsRunning(handle: Long): Boolean
    @JvmStatic external fun nativeStats(handle: Long): String
    /** Blocking — call from a background dispatcher. */
    @JvmStatic external fun nativeProbe(strategyJson: String, hostsJson: String, dnsJson: String, timeoutMs: Long): String
    @JvmStatic external fun nativeValidateStrategy(json: String): String
    @JvmStatic external fun nativeLastError(): String
    @JvmStatic external fun nativeVersion(): String
}
