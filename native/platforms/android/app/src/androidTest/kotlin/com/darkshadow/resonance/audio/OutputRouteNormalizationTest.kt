package com.darkshadow.resonance.audio

import android.media.AudioDeviceInfo
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class OutputRouteNormalizationTest {
    @Test
    fun normalizesTransportsDeviceKeysAndRates() {
        val bt = normalizeOutputRoute(
            AudioDeviceInfo.TYPE_BLUETOOTH_A2DP,
            "aa:bb:cc:dd:ee:ff",
            " AirPods ",
            intArrayOf(44_100, 48_000),
        )
        assertEquals("bt", bt.transport)
        assertEquals("AA:BB:CC:DD:EE:FF", bt.deviceKey)
        assertEquals("AirPods", bt.displayName)
        assertEquals(48_000, bt.maxSampleRateHz)

        val wired = normalizeOutputRoute(
            AudioDeviceInfo.TYPE_WIRED_HEADPHONES,
            "",
            "Wired Headphones",
            intArrayOf(48_000),
        )
        assertEquals("wired", wired.transport)
        assertEquals("wired-headphones", wired.deviceKey)
        assertEquals("Wired Headphones", wired.displayName)

        val usb = normalizeOutputRoute(
            AudioDeviceInfo.TYPE_USB_HEADSET,
            null,
            "USB Audio",
            intArrayOf(96_000),
        )
        assertEquals("usb", usb.transport)
        assertEquals("usb-audio", usb.deviceKey)
        assertEquals(96_000, usb.maxSampleRateHz)

        val speaker = normalizeOutputRoute(
            AudioDeviceInfo.TYPE_BUILTIN_SPEAKER,
            null,
            "",
            null,
        )
        assertEquals("speaker", speaker.transport)
        assertEquals("speaker-default", speaker.deviceKey)
        assertEquals("Speaker", speaker.displayName)
        assertEquals(48_000, speaker.maxSampleRateHz)
    }
}
