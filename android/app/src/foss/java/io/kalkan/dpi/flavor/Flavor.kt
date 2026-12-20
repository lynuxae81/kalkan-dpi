package io.kalkan.dpi.flavor

import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Favorite
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import io.kalkan.dpi.R
import io.kalkan.dpi.ui.screens.SectionCard

/** "Destek Ol / Bağış" section shown in Settings. */
@Composable
fun FlavorSupportSection() {
    val ctx = LocalContext.current
    SectionCard("Destek Ol / Bağış") {
        Text(
            "Kalkan tamamen açık kaynaklıdır; reklam, izleyici ya da kapalı kaynak SDK içermez. " +
                "Geliştirmeyi sürdürmek için bağış yapabilirsin.",
            style = MaterialTheme.typography.bodyMedium,
        )
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedButton(onClick = { open(ctx, ctx.getString(R.string.donate_url_primary)) }) {
                Icon(Icons.Filled.Favorite, contentDescription = null)
                Text(" " + stringResource(R.string.donate_label_primary))
            }
            OutlinedButton(onClick = { open(ctx, ctx.getString(R.string.source_url)) }) { Text("Kaynak kod") }
        }
    }
}

private fun open(ctx: Context, url: String) {
    runCatching { ctx.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }
}
