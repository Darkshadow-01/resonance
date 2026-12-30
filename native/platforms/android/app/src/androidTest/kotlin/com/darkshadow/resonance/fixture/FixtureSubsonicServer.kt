package com.darkshadow.resonance.fixture

import java.io.BufferedInputStream
import java.io.OutputStream
import java.net.ServerSocket
import java.net.Socket
import androidx.test.platform.app.InstrumentationRegistry
import java.security.MessageDigest
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicLong
import kotlin.concurrent.thread
import org.json.JSONArray
import org.json.JSONObject

data class FixtureMutation(
    val endpoint: String,
    val params: Map<String, String>,
)

/**
 * Deterministic in-process OpenSubsonic fixture for instrumented verification.
 * Never shipped in production; listens on loopback with fixed synthetic rows.
 */
class FixtureSubsonicServer(
    private val username: String = USERNAME,
    private val password: String = PASSWORD,
    private val salt: String = SALT,
    private val albumCount: Int = ALBUM_COUNT,
) {
    private val socket = ServerSocket(0, 50, java.net.InetAddress.getByName("127.0.0.1"))
    private val running = AtomicBoolean(true)
    private val streamFailure = AtomicBoolean(false)
    private val transcodeOffsetSupported = AtomicBoolean(true)
    private val streamChunkDelayMs = AtomicLong(0)
    private val offline = AtomicBoolean(false)
    private val syncFailure = AtomicBoolean(false)
    private val conflict = AtomicBoolean(false)
    private val applyThenFailOnce = AtomicBoolean(false)
    private val corruptStreamOnce = AtomicBoolean(false)
    private val nextPlaylist = AtomicInteger(1)
    private val flacBytes: ByteArray =
        InstrumentationRegistry.getInstrumentation().context.assets.open("tone.flac").use { it.readBytes() }
    private val aacBytes: ByteArray =
        InstrumentationRegistry.getInstrumentation().context.assets.open("tone.m4a").use { it.readBytes() }
    private val mp3Bytes: ByteArray =
        InstrumentationRegistry.getInstrumentation().context.assets.open("tone.mp3").use { it.readBytes() }
    private val flacMedia = OriginalMedia("flac", "audio/flac", flacBytes, 900, 44_100)
    private val aacMedia = OriginalMedia("m4a", "audio/mp4", aacBytes, 128, 48_000)
    private val mp3Media = OriginalMedia("mp3", "audio/mpeg", mp3Bytes, 128, 48_000)

    private data class OriginalMedia(
        val suffix: String,
        val contentType: String,
        val bytes: ByteArray,
        val bitRateKbps: Int,
        val samplingRateHz: Int,
        val sha256: String = sha256Hex(bytes),
    )

    private fun originalMedia(albumNumber: Int): OriginalMedia = when (albumNumber) {
        31 -> aacMedia
        32 -> mp3Media
        else -> flacMedia
    }

    private fun albumNumberForTrackId(id: String): Int =
        id.split('-').getOrNull(1)?.toIntOrNull() ?: 1
    private val worker = thread(start = true, name = "fixture-subsonic") {
        while (running.get()) {
            val client = try {
                socket.accept()
            } catch (_: Exception) {
                break
            }
            try {
                handle(client)
            } catch (_: Exception) {
                // Fixture is permissive: a dropped test connection must not stop the server.
            } finally {
                runCatching { client.close() }
            }
        }
    }

    val baseUrl: String = "http://127.0.0.1:${socket.localPort}"
    val expectedToken: String = md5Hex(password + salt)
    val requestLog = java.util.Collections.synchronizedList(mutableListOf<String>())
    val streamRequestLog = java.util.Collections.synchronizedList(mutableListOf<String>())
    val mutationRequestLog = java.util.Collections.synchronizedList(mutableListOf<FixtureMutation>())
    val appliedMutations = java.util.Collections.synchronizedList(mutableListOf<FixtureMutation>())

    fun setStreamFailure(failing: Boolean) {
        streamFailure.set(failing)
    }

    fun setTranscodeOffsetSupported(supported: Boolean) {
        transcodeOffsetSupported.set(supported)
    }

    fun setStreamChunkDelayMs(delayMs: Long) {
        streamChunkDelayMs.set(delayMs)
    }

    fun setOffline(offlineMode: Boolean) {
        offline.set(offlineMode)
    }

    fun setSyncFailure(failing: Boolean) {
        syncFailure.set(failing)
    }

    fun setConflict(conflictMode: Boolean) {
        conflict.set(conflictMode)
    }

    fun setApplyThenFailOnce(failOnce: Boolean) {
        applyThenFailOnce.set(failOnce)
    }

    /** Serves one stream response with a flipped byte, preserving the byte length. */
    fun setCorruptStreamOnce(corrupt: Boolean) {
        corruptStreamOnce.set(corrupt)
    }

    fun stop() {
        running.set(false)
        runCatching { socket.close() }
        worker.join(2_000)
    }

    private fun handle(client: Socket) {
        client.soTimeout = 3_000
        val input = BufferedInputStream(client.getInputStream())
        val request = readHeaders(input)
        val lines = request.split("\r\n", "\n")
        val requestLine = lines.firstOrNull() ?: return
        val parts = requestLine.split(' ')
        val method = parts.getOrNull(0) ?: ""
        if (parts.size < 2 || (method != "GET" && method != "HEAD")) {
            val body = JSONObject().put("subsonic-response", errorJson(0)).toString()
            respond(client, 405, "application/json", body.toByteArray(Charsets.UTF_8), method)
            return
        }
        val headers = lines.drop(1)
            .mapNotNull { line ->
                val idx = line.indexOf(':')
                if (idx <= 0) null else line.substring(0, idx).trim().lowercase() to line.substring(idx + 1).trim()
            }
            .toMap()
        val target = parts[1]
        val path = target.substringBefore('?')
        val query = target.substringAfter('?', "")
        val params = query.split('&')
            .filter { it.contains('=') }
            .associate { pair ->
                val (k, v) = pair.split('=', limit = 2)
                k to v
            }
        requestLog += path

        // Subsonic clients pick a per-request salt; the server derives the token from it.
        val requestSalt = params["s"]
        val authed = params["u"] == username &&
            !requestSalt.isNullOrEmpty() &&
            params["t"] == md5Hex(password + requestSalt)
        if (!authed) {
            respondJson(client, authErrorJson())
            return
        }
        if (isMutationPath(path)) {
            handleMutation(client, path, params)
            return
        }
        if (syncFailure.get() && path == "/rest/getArtists") {
            respond(client, 503, "application/json", ByteArray(0))
            return
        }
        when (path) {
            "/rest/ping" -> respondJson(
                client,
                JSONObject()
                    .put("status", "ok")
                    .put("version", "1.16.1")
                    .put("openSubsonic", true),
            )
            "/rest/getOpenSubsonicExtensions" -> respondJson(
                client,
                getOpenSubsonicExtensionsJson(),
            )
            "/rest/getArtists" -> respondJson(client, getArtistsJson())
            "/rest/getAlbumList2" -> {
                val offset = params["offset"]?.toIntOrNull() ?: 0
                val size = params["size"]?.toIntOrNull() ?: 10
                respondJson(client, getAlbumListJson(offset, size))
            }
            "/rest/getAlbum" -> {
                val id = params["id"] ?: ""
                respondJson(client, getAlbumJson(id))
            }
            "/rest/getCoverArt" -> {
                val bytes = android.util.Base64.decode(ONE_PIXEL_PNG, android.util.Base64.DEFAULT)
                respond(client, 200, "image/png", bytes, method)
            }
            "/rest/stream" -> handleStream(client, method, params, headers)
            else -> respondJson(client, errorJson(0))
        }
    }

    private fun isMutationPath(path: String): Boolean = path in setOf(
        "/rest/star",
        "/rest/unstar",
        "/rest/setRating",
        "/rest/scrobble",
        "/rest/createPlaylist",
        "/rest/updatePlaylist",
    )

    private fun handleMutation(client: Socket, path: String, params: Map<String, String>) {
        val record = FixtureMutation(
            endpoint = path.removePrefix("/rest/"),
            params = params,
        )
        mutationRequestLog += record
        if (offline.get()) {
            respond(client, 503, "application/json", ByteArray(0))
            return
        }
        if (conflict.get()) {
            respondJson(client, errorJson(70))
            return
        }
        val response = if (record.endpoint == "createPlaylist") {
            JSONObject()
                .put("status", "ok")
                .put("version", "1.16.1")
                .put("openSubsonic", true)
                .put(
                    "playlist",
                    JSONObject()
                        .put("id", "pl-remote-${nextPlaylist.getAndIncrement()}")
                        .put("name", params["name"] ?: ""),
                )
        } else {
            JSONObject()
                .put("status", "ok")
                .put("version", "1.16.1")
                .put("openSubsonic", true)
        }
        appliedMutations += record
        if (applyThenFailOnce.getAndSet(false)) {
            respond(client, 503, "application/json", ByteArray(0))
            return
        }
        respondJson(client, response)
    }

    private fun getOpenSubsonicExtensionsJson(): JSONObject {
        val extensions = JSONArray()
        if (transcodeOffsetSupported.get()) {
            extensions.put(
                JSONObject()
                    .put("name", "transcodeOffset")
                    .put("versions", JSONArray().put(1)),
            )
        }
        return JSONObject()
            .put("status", "ok")
            .put("version", "1.16.1")
            .put("openSubsonic", true)
            .put("openSubsonicExtensions", extensions)
    }

    private fun handleStream(
        client: Socket,
        method: String,
        params: Map<String, String>,
        headers: Map<String, String>,
    ) {
        val id = params["id"] ?: ""
        val format = params["format"] ?: ""
        val range = headers["range"]
        val timeOffset = params["timeOffset"]?.toIntOrNull()
        val offsetSuffix = timeOffset?.let { " timeOffset=$it" } ?: ""
        streamRequestLog += "$method /rest/stream id=$id format=$format range=${range ?: ""}$offsetSuffix"
        val isTranscode = format == "mp3"
        val original = originalMedia(albumNumberForTrackId(id))
        val contentType = if (isTranscode) "audio/mpeg" else original.contentType
        if (streamFailure.get()) {
            respond(client, 503, contentType, ByteArray(0), method)
            return
        }
        val payload = if (isTranscode) {
            if ((timeOffset ?: 0) > 0) {
                sliceMp3FromSeconds(mp3Bytes, timeOffset!!)
            } else {
                mp3Bytes
            }
        } else {
            original.bytes
        }
        val bytes = if (corruptStreamOnce.getAndSet(false) && payload.isNotEmpty()) {
            payload.copyOf().also { copy ->
                copy[copy.size / 2] = (copy[copy.size / 2].toInt() xor 0xFF).toByte()
            }
        } else {
            payload
        }
        val total = bytes.size
        val rangeHeader = range
        if (rangeHeader != null) {
            val spec = rangeHeader.removePrefix("bytes=")
            val startText = spec.substringBefore('-')
            val endText = spec.substringAfter('-', "")
            val start = startText.toIntOrNull()
            if (!rangeHeader.startsWith("bytes=") || start == null || start >= total) {
                respond(client, 416, "text/plain", ByteArray(0), method)
                return
            }
            val end = (endText.toIntOrNull() ?: (total - 1)).coerceAtMost(total - 1)
            if (start > end) {
                respond(client, 416, "text/plain", ByteArray(0), method)
                return
            }
            val body = bytes.copyOfRange(start, end + 1)
            respond(
                client,
                206,
                contentType,
                body,
                method,
                listOf(
                    "Accept-Ranges: bytes",
                    "Content-Range: bytes $start-$end/$total",
                ),
            )
            return
        }
        respond(client, 200, contentType, bytes, method, listOf("Accept-Ranges: bytes"))
    }

    private fun sliceMp3FromSeconds(bytes: ByteArray, offsetSec: Int): ByteArray {
        if (offsetSec <= 0) return bytes
        val targetMs = offsetSec.toLong() * 1_000L
        var pos = 0
        var elapsedMs = 0L
        while (pos + 4 <= bytes.size) {
            val b0 = bytes[pos].toInt() and 0xFF
            val b1 = bytes[pos + 1].toInt() and 0xFF
            if (b0 != 0xFF || (b1 and 0xE0) != 0xE0) {
                pos += 1
                continue
            }
            val version = (b1 shr 3) and 0x03
            val layer = (b1 shr 1) and 0x03
            val b2 = bytes[pos + 2].toInt() and 0xFF
            val bitrateIdx = (b2 shr 4) and 0x0F
            val sampleRateIdx = (b2 shr 2) and 0x03
            val padding = (b2 shr 1) and 0x01
            val bitrateKbps = when (bitrateIdx) {
                1 -> 32; 2 -> 40; 3 -> 48; 4 -> 56; 5 -> 64; 6 -> 80
                7 -> 96; 8 -> 112; 9 -> 128; 10 -> 160; 11 -> 192
                12 -> 224; 13 -> 256; 14 -> 320
                else -> 0
            }
            val sampleRate = when (sampleRateIdx) {
                0 -> 44_100; 1 -> 48_000; 2 -> 32_000
                else -> 0
            }
            if (version != 3 || layer != 1 || bitrateKbps == 0 || sampleRate == 0) {
                pos += 1
                continue
            }
            val frameLen = 144 * bitrateKbps * 1_000 / sampleRate + padding
            if (frameLen <= 0 || pos + frameLen > bytes.size) break
            if (elapsedMs >= targetMs) return bytes.copyOfRange(pos, bytes.size)
            elapsedMs += 1_152L * 1_000L / sampleRate
            pos += frameLen
        }
        return ByteArray(0)
    }

    private fun readHeaders(input: BufferedInputStream): String {
        val out = StringBuilder()
        while (out.length < 64 * 1024) {
            val b = input.read()
            if (b < 0) break
            out.append(b.toChar())
            if (b == '\n'.code && (out.endsWith("\r\n\r\n") || out.endsWith("\n\n"))) break
        }
        return out.toString()
    }

    private fun respondJson(client: Socket, response: JSONObject) {
        val body = JSONObject().put("subsonic-response", response).toString().toByteArray()
        respond(client, 200, "application/json", body)
    }

    private fun respond(
        client: Socket,
        status: Int,
        contentType: String,
        body: ByteArray,
        method: String = "GET",
        extraHeaders: List<String> = emptyList(),
    ) {
        val out: OutputStream = client.getOutputStream()
        val reason = when (status) {
            200 -> "OK"
            206 -> "Partial Content"
            405 -> "Method Not Allowed"
            416 -> "Range Not Satisfiable"
            503 -> "Service Unavailable"
            else -> "Error"
        }
        val extra = if (extraHeaders.isEmpty()) "" else extraHeaders.joinToString("\r\n") + "\r\n"
        val header = "HTTP/1.1 $status $reason\r\n" +
            "Content-Type: $contentType\r\n" +
            "Content-Length: ${body.size}\r\n" +
            extra +
            "Connection: close\r\n\r\n"
        out.write(header.toByteArray())
        if (method != "HEAD") {
            val delayMs = streamChunkDelayMs.get()
            if (delayMs <= 0L) {
                out.write(body)
            } else {
                var offset = 0
                while (offset < body.size) {
                    val end = minOf(offset + 4096, body.size)
                    out.write(body, offset, end - offset)
                    out.flush()
                    if (end < body.size) Thread.sleep(delayMs)
                    offset = end
                }
            }
        }
        out.flush()
    }

    private fun errorJson(code: Int): JSONObject = JSONObject()
        .put("status", "failed")
        .put("version", "1.16.1")
        .put("error", JSONObject().put("code", code).put("message", "failed"))

    private fun authErrorJson(): JSONObject = JSONObject()
        .put("status", "failed")
        .put("version", "1.16.1")
        .put("openSubsonic", true)
        .put("error", JSONObject().put("code", 40).put("message", "Wrong username or password"))

    private fun getArtistsJson(): JSONObject {
        val artists = JSONArray()
            .put(JSONObject().put("id", "ar-1").put("name", "Fixture Artist").put("albumCount", albumCount))
            .put(JSONObject().put("id", "ar-2").put("name", "Second Artist").put("albumCount", 0))
        val indexes = JSONArray().put(JSONObject().put("name", "F").put("artist", artists))
        return JSONObject()
            .put("status", "ok")
            .put("version", "1.16.1")
            .put("openSubsonic", true)
            .put("artists", JSONObject().put("index", indexes))
    }

    private fun getAlbumListJson(offset: Int, size: Int): JSONObject {
        val albums = JSONArray()
        if (offset < albumCount) {
            val end = minOf(offset + size, albumCount)
            for (i in offset until end) albums.put(albumJson(i + 1))
        }
        return JSONObject()
            .put("status", "ok")
            .put("version", "1.16.1")
            .put("openSubsonic", true)
            .put("albumList2", JSONObject().put("album", albums))
    }

    private fun albumJson(number: Int): JSONObject {
        val id = "al-%02d".format(number)
        return JSONObject()
            .put("id", id)
            .put("name", "Album %02d".format(number))
            .put("artist", "Fixture Artist")
            .put("artistId", "ar-1")
            .put("year", 2024)
            .put("genre", "Test")
            .put("songCount", 2)
            .put("duration", 240)
            .put("coverArt", id)
    }

    private fun getAlbumJson(albumId: String): JSONObject {
        val number = albumId.removePrefix("al-").toIntOrNull() ?: 1
        val media = originalMedia(number)
        val songs = JSONArray()
        for (track in 1..2) {
            songs.put(
                JSONObject()
                    .put("id", "tr-%02d-%d".format(number, track))
                    .put("title", "Track $track")
                    .put("artist", "Fixture Artist")
                    .put("artistId", "ar-1")
                    .put("album", "Album %02d".format(number))
                    .put("albumId", albumId)
                    .put("track", track)
                    .put("discNumber", 1)
                    .put("year", 2024)
                    .put("genre", "Test")
                    .put("duration", 120)
                    .put("coverArt", albumId)
                    .put("suffix", media.suffix)
                    .put("bitRate", media.bitRateKbps)
                    .put("samplingRate", media.samplingRateHz)
                    .put("bitDepth", 16)
                    .put("channelCount", 2)
                    .put("size", media.bytes.size)
                    .put("sha256", media.sha256)
                    .put(
                        "replayGain",
                        JSONObject()
                            .put("trackGain", -3.0)
                            .put("trackPeak", 0.95)
                            .put("albumGain", -2.5)
                            .put("albumPeak", 0.99),
                    ),
            )
        }
        return JSONObject()
            .put("status", "ok")
            .put("version", "1.16.1")
            .put("openSubsonic", true)
            .put(
                "album",
                JSONObject()
                    .put("id", albumId)
                    .put("name", "Album %02d".format(number))
                    .put("artist", "Fixture Artist")
                    .put("artistId", "ar-1")
                    .put("coverArt", albumId)
                    .put("song", songs),
            )
    }

    companion object {
        const val USERNAME = "resonance-user"
        const val PASSWORD = "correct horse battery staple"
        const val SALT = "fixture-salt"
        const val ALBUM_COUNT = 32

        private const val ONE_PIXEL_PNG =
            "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII="

        private fun md5Hex(value: String): String {
            val digest = MessageDigest.getInstance("MD5").digest(value.toByteArray(Charsets.UTF_8))
            return digest.joinToString("") { "%02x".format(it) }
        }

        private fun sha256Hex(value: ByteArray): String {
            val digest = MessageDigest.getInstance("SHA-256").digest(value)
            return digest.joinToString("") { "%02x".format(it) }
        }
    }
}
