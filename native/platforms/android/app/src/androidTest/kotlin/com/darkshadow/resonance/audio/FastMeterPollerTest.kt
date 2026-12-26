package com.darkshadow.resonance.audio

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import java.util.concurrent.atomic.AtomicInteger

@RunWith(AndroidJUnit4::class)
class FastMeterPollerTest {
    @Test
    fun pollsOnFramesOnlyWhileRunning() {
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        val callbacks = AtomicInteger(0)
        lateinit var poller: FastMeterPoller

        instrumentation.runOnMainSync {
            poller = FastMeterPoller { _, _, _, _ -> callbacks.incrementAndGet() }
            poller.start()
            assertTrue(poller.isRunning)
            poller.start()
            assertTrue(poller.isRunning)
        }

        val deadline = System.currentTimeMillis() + 2_000
        while (callbacks.get() == 0 && System.currentTimeMillis() < deadline) {
            Thread.sleep(10)
        }
        assertTrue("expected Choreographer frame callback while running", callbacks.get() > 0)

        instrumentation.runOnMainSync {
            poller.stop()
            assertFalse(poller.isRunning)
            poller.stop()
            assertFalse(poller.isRunning)
        }
        val countAfterStop = callbacks.get()
        Thread.sleep(150)
        instrumentation.runOnMainSync { assertEquals(countAfterStop, callbacks.get()) }
    }
}
