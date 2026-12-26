package com.darkshadow.resonance.features

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.unit.dp
import com.darkshadow.resonance.core.CoreClient

/**
 * LibraryFeature: Virtualized LazyVerticalGrid backed by keyset-paged SQLite slices.
 * Never loads full catalog lists into JVM heap.
 */
@Composable
fun LibraryFeatureScreen(core: CoreClient) {
    val library by core.library.collectAsState()

    Column(modifier = Modifier.fillMaxSize()) {
        Text(
            text = "Library · ${library?.albumCount ?: 0UL} albums",
            style = MaterialTheme.typography.headlineSmall,
            modifier = Modifier.padding(horizontal = 16.dp, vertical = 12.dp),
        )
        LazyVerticalGrid(
            columns = GridCells.Adaptive(minSize = 156.dp),
            contentPadding = PaddingValues(16.dp),
            horizontalArrangement = Arrangement.spacedBy(16.dp),
            verticalArrangement = Arrangement.spacedBy(20.dp),
        ) {
            // TODO: Wire Coil 3 with exact pixel sizing + hardware bitmaps to keyset-paged rows.
            items(count = 12, key = { "placeholder-$it" }) { idx ->
                Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    Box(
                        modifier = Modifier
                            .fillMaxWidth()
                            .aspectRatio(1f)
                            .clip(RoundedCornerShape(12.dp))
                            .background(MaterialTheme.colorScheme.surfaceVariant),
                    )
                    Text(text = "Album ${idx + 1}", style = MaterialTheme.typography.bodyMedium)
                    Text(text = "Paged row", style = MaterialTheme.typography.labelSmall)
                }
            }
        }
    }
}
