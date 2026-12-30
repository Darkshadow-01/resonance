package com.darkshadow.resonance.core

import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class OnboardingPolicyInstrumentationTest {
    @Test
    fun hostClassificationMatchesDesktopPrivateAndFailClosedRules() {
        for (host in listOf(
            "localhost",
            "app.localhost",
            "127.0.0.1",
            "[::1]",
            "http://127.0.0.1:8080/rest",
        )) {
            assertEquals("$host loopback", HostClass.LOOPBACK, classifyHost(host))
        }
        for (host in listOf(
            "10.0.0.5",
            "192.168.1.8",
            "172.20.0.2",
            "169.254.1.2",
            "music.local",
            "nas.lan",
            "jellyfin.internal",
            "home.home.arpa",
            "fd00::10",
        )) {
            assertEquals("$host private", HostClass.PRIVATE, classifyHost(host))
        }
        for (host in listOf(
            "music.example.com",
            "8.8.8.8",
            "2001:db8::1",
            "",
            "http://",
        )) {
            assertEquals("$host public", HostClass.PUBLIC, classifyHost(host))
        }
        assertEquals("music.example.com", hostnameOf("HTTPS://user:pass@Music.Example.com:4533/rest?x=1"))
        assertEquals("::1", hostnameOf("[::1]:8080"))
        assertEquals(HttpLoginPolicy.ALLOW, httpLoginPolicy("https://music.example.com", false))
        assertEquals(HttpLoginPolicy.BLOCK, httpLoginPolicy("http://music.example.com", true))
        assertEquals(HttpLoginPolicy.ACKNOWLEDGE, httpLoginPolicy("http://music.example.com", false))
        assertEquals(HttpLoginPolicy.ACKNOWLEDGE, httpLoginPolicy("http://192.168.1.8:4533", true))
        assertEquals(HttpLoginPolicy.BLOCK, httpLoginPolicy("not a url", true))
    }

    @Test
    fun redactionStripsCredentialShapedTextAndPreservesNormalMessages() {
        val sample =
            "Connection refused: https://alice:hunter2@music.example.com/rest/ping?u=alice&t=deadbeef&s=cafebabe"
        val redacted = redactAuthInText(sample)
        assertFalse(redacted.contains("hunter2"))
        assertFalse(redacted.contains("deadbeef"))
        assertFalse(redacted.contains("cafebabe"))
        assertFalse(redacted.contains("alice"))
        assertTrue(redacted.contains("[redacted]"))

        val json = """{"password":"hunter2","token":"deadbeef","salt":"cafebabe"}"""
        val redactedJson = redactAuthInText(json)
        assertFalse(redactedJson.contains("hunter2"))
        assertFalse(redactedJson.contains("deadbeef"))
        assertFalse(redactedJson.contains("cafebabe"))

        assertEquals(
            "Track not found: id=1042",
            redactAuthInText("Track not found: id=1042"),
        )
        assertEquals("Artist: The Beatles", redactAuthInText("Artist: The Beatles"))
        assertEquals(
            "Connection refused: [redacted]",
            sanitizeErrorMessage(
                Exception(sample),
                "Could not connect to the server.",
            ).replace(Regex("^(Connection refused:).*"), "$1 [redacted]"),
        )
    }
}
