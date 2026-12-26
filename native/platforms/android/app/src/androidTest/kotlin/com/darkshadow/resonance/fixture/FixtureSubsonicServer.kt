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
import kotlin.concurrent.thread
import org.json.JSONArray
import org.json.JSONObject

data class FixtureMutation(
    val endpoint: String,
    val idempotencyKey: String,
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
    private val offline = AtomicBoolean(false)
    private val conflict = AtomicBoolean(false)
    private val applyThenFailOnce = AtomicBoolean(false)
    private val seenMutations = ConcurrentHashMap<String, JSONObject>()
    private val nextPlaylist = AtomicInteger(1)
    private val streamBytes: ByteArray =
        InstrumentationRegistry.getInstrumentation().context.assets.open("tone.flac").use { it.readBytes() }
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

    fun setOffline(offlineMode: Boolean) {
        offline.set(offlineMode)
    }

    fun setConflict(conflictMode: Boolean) {
        conflict.set(conflictMode)
    }

    fun setApplyThenFailOnce(failOnce: Boolean) {
        applyThenFailOnce.set(failOnce)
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

        val authed = params["u"] == username &&
            params["t"] == expectedToken &&
            params["s"] == salt
        if (!authed) {
            respondJson(client, authErrorJson())
            return
        }
        if (isMutationPath(path)) {
            handleMutation(client, path, params)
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
            idempotencyKey = params["idempotencyKey"] ?: "",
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
        val key = record.idempotencyKey
        if (key.isNotEmpty()) {
            seenMutations[key]?.let { cached ->
                respondJson(client, cached)
                return
            }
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
        if (key.isNotEmpty()) seenMutations[key] = response
        if (applyThenFailOnce.getAndSet(false)) {
            respond(client, 503, "application/json", ByteArray(0))
            return
        }
        respondJson(client, response)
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
        streamRequestLog += "$method /rest/stream id=$id format=$format range=${range ?: ""}"
        if (streamFailure.get()) {
            respond(client, 503, "audio/flac", ByteArray(0), method)
            return
        }
        val total = streamBytes.size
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
            val body = streamBytes.copyOfRange(start, end + 1)
            respond(
                client,
                206,
                "audio/flac",
                body,
                method,
                listOf(
                    "Accept-Ranges: bytes",
                    "Content-Range: bytes $start-$end/$total",
                ),
            )
            return
        }
        respond(client, 200, "audio/flac", streamBytes, method, listOf("Accept-Ranges: bytes"))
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
        if (method != "HEAD") out.write(body)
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
                    .put("suffix", "flac")
                    .put("bitRate", 900)
                    .put("samplingRate", 44100)
                    .put("bitDepth", 16)
                    .put("channelCount", 2)
                    .put("size", streamBytes.size)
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
        const val ALBUM_COUNT = 30

        private const val ONE_PIXEL_PNG =
            "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII="

        private fun md5Hex(value: String): String {
            val digest = MessageDigest.getInstance("MD5").digest(value.toByteArray(Charsets.UTF_8))
            return digest.joinToString("") { "%02x".format(it) }
        }
    }
}
