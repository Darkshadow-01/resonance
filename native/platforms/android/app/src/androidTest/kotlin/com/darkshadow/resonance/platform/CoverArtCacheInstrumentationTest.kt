package com.darkshadow.resonance.platform

import android.graphics.Bitmap
import android.graphics.Color
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import coil3.SingletonImageLoader
import coil3.request.ImageRequest
import coil3.request.SuccessResult
import coil3.size.Precision
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File

@RunWith(AndroidJUnit4::class)
class CoverArtCacheInstrumentationTest {
    @Test
    fun cachesAreBoundedAndArtworkIsDownsampledToRequestedSize() = runBlocking {
        val context = InstrumentationRegistry.getInstrumentation().targetContext.applicationContext
        CoverArtLoader.install(context)
        val loader = SingletonImageLoader.get(context)
        val memoryCache = requireNotNull(loader.memoryCache)
        val diskCache = requireNotNull(loader.diskCache)

        val runtimeMax = Runtime.getRuntime().maxMemory()
        assertTrue("memory cache must be bounded: ${memoryCache.maxSize}", memoryCache.maxSize > 0L)
        assertTrue(
            "memory cache must stay within 15% of heap: ${memoryCache.maxSize} > $runtimeMax",
            memoryCache.maxSize <= runtimeMax * 15 / 100,
        )
        assertEquals(64L * 1024L * 1024L, diskCache.maxSize)

        val source = File(context.cacheDir, "cover-downsample-${System.nanoTime()}.png")
        val bitmap = Bitmap.createBitmap(1024, 1024, Bitmap.Config.ARGB_8888).apply {
            eraseColor(Color.rgb(64, 128, 192))
        }
        try {
            source.outputStream().use { out ->
                assertTrue(bitmap.compress(Bitmap.CompressFormat.PNG, 100, out))
            }
            val request = ImageRequest.Builder(context)
                .data(source)
                .size(128, 128)
                .precision(Precision.EXACT)
                .memoryCacheKey("cover-test:${source.name}:128")
                .diskCacheKey("cover-test:${source.name}:128")
                .build()
            val result = loader.execute(request)
            assertTrue("cover decode failed: $result", result is SuccessResult)
            val image = (result as SuccessResult).image
            assertEquals(128, image.width)
            assertEquals(128, image.height)
            assertTrue("decoded image must be downsampled", image.size < 1024L * 1024L * 4L)
        } finally {
            bitmap.recycle()
            source.delete()
        }
    }
}
