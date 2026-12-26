package com.darkshadow.resonance.fixture

import java.io.BufferedInputStream
import java.io.OutputStream
import java.net.ServerSocket
import java.net.Socket
import java.security.MessageDigest
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.concurrent.thread
import org.json.JSONArray
import org.json.JSONObject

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

    fun stop() {
        running.set(false)
        runCatching { socket.close() }
        worker.join(2_000)
    }

    private fun handle(client: Socket) {
        client.soTimeout = 3_000
        val input = BufferedInputStream(client.getInputStream())
        val request = readHeaders(input)
        val requestLine = request.lineSequence().firstOrNull() ?: return
        val parts = requestLine.split(' ')
        if (parts.size < 2 || parts[0] != "GET") {
            val body = JSONObject().put("subsonic-response", errorJson(0)).toString()
            respond(client, 405, "application/json", body.toByteArray(Charsets.UTF_8))
            return
        }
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
                respond(client, 200, "image/png", bytes)
            }
            else -> respondJson(client, errorJson(0))
        }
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

    private fun respond(client: Socket, status: Int, contentType: String, body: ByteArray) {
        val out: OutputStream = client.getOutputStream()
        val header = "HTTP/1.1 $status OK\r\n" +
            "Content-Type: $contentType\r\n" +
            "Content-Length: ${body.size}\r\n" +
            "Connection: close\r\n\r\n"
        out.write(header.toByteArray())
        out.write(body)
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
                    .put("size", 1024)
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
