package io.kalkan.dpi.ui.theme

import android.os.Build
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.material3.dynamicLightColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext

private val Light = lightColorScheme(primary = Color(0xFF0B6E4F), secondary = Color(0xFF4C6358), tertiary = Color(0xFF3D6373))
private val Dark = darkColorScheme(primary = Color(0xFF7DDBB0), secondary = Color(0xFFB3CCBE), tertiary = Color(0xFFA5CCDF))

/** Material 3 with Dynamic Color (Android 12+, e.g. One UI on Galaxy A25), brand palette otherwise. */
@Composable
fun KalkanTheme(content: @Composable () -> Unit) {
    val dark = isSystemInDarkTheme()
    val ctx = LocalContext.current
    val scheme = when {
        Build.VERSION.SDK_INT >= Build.VERSION_CODES.S -> if (dark) dynamicDarkColorScheme(ctx) else dynamicLightColorScheme(ctx)
        dark -> Dark
        else -> Light
    }
    MaterialTheme(colorScheme = scheme, content = content)
}
