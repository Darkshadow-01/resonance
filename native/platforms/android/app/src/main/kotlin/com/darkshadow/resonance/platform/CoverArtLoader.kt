package com.darkshadow.resonance.platform

import android.content.Context
import coil3.ImageLoader
import coil3.SingletonImageLoader
import coil3.disk.DiskCache
import coil3.disk.directory
import coil3.memory.MemoryCache

/** Configures the singleton Coil loader with bounded memory and disk caches. */
object CoverArtLoader {
    private const val MEMORY_CACHE_FRACTION = 0.15
    private const val DISK_CACHE_BYTES = 64L * 1024 * 1024

    fun install(context: Context) {
        SingletonImageLoader.setSafe { appContext ->
            ImageLoader.Builder(appContext)
                .memoryCache {
                    MemoryCache.Builder()
                        .maxSizePercent(appContext, MEMORY_CACHE_FRACTION)
                        .build()
                }
                .diskCache {
                    DiskCache.Builder()
                        .directory(appContext.cacheDir.resolve("cover-art-cache"))
                        .maxSizeBytes(DISK_CACHE_BYTES)
                        .build()
                }
                .build()
        }
    }
}
