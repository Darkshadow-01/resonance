package com.darkshadow.resonance.core

import uniffi.resonance.FfiException
import java.util.Locale

enum class HostClass { LOOPBACK, PRIVATE, PUBLIC }

enum class HttpLoginPolicy { ALLOW, ACKNOWLEDGE, BLOCK }

/** Extracts a lowercase host from a URL or bare host; malformed input stays empty. */
fun hostnameOf(input: String): String {
    var value = input.trim().lowercase(Locale.US)
    if (value.isEmpty()) return ""
    val scheme = Regex("^[a-z][a-z0-9+.-]*://").find(value)
    if (scheme != null) value = value.substring(scheme.value.length)
    val at = value.lastIndexOf('@')
    if (at >= 0) value = value.substring(at + 1)
    val cut = value.indexOfFirst { it == '/' || it == '?' || it == '#' }
    if (cut >= 0) value = value.substring(0, cut)
    if (value.startsWith("[")) {
        val end = value.indexOf(']')
        return if (end > 0) value.substring(1, end) else value.substring(1)
    }
    if (value.count { it == ':' } == 1) {
        val colon = value.lastIndexOf(':')
        if (value.substring(colon + 1).all { it.isDigit() }) {
            value = value.substring(0, colon)
        }
    }
    return value
}

/** Mirrors the Rust Require-HTTPS policy: loopback/LAN vs public hosts. */
fun classifyHost(input: String): HostClass {
    val host = hostnameOf(input)
    if (host.isEmpty()) return HostClass.PUBLIC
    if (host.contains(':')) {
        if (host == "::1" || host == "0:0:0:0:0:0:0:1") return HostClass.LOOPBACK
        val prefix = host.substringBefore(':')
        val isUniqueLocal = prefix.length == 4 &&
            prefix[0] == 'f' &&
            (prefix[1] == 'c' || prefix[1] == 'd') &&
            prefix.drop(2).all { it in '0'..'9' || it in 'a'..'f' }
        return if (isUniqueLocal) HostClass.PRIVATE else HostClass.PUBLIC
    }
    val parts = host.split('.')
    if (parts.size == 4 && parts.all { it.isNotEmpty() && it.length <= 3 && it.all(Char::isDigit) }) {
        val octets = parts.map { it.toInt() }
        if (octets.all { it in 0..255 }) {
            val first = octets[0]
            val second = octets[1]
            return when {
                first == 127 -> HostClass.LOOPBACK
                first == 10 -> HostClass.PRIVATE
                first == 192 && second == 168 -> HostClass.PRIVATE
                first == 172 && second in 16..31 -> HostClass.PRIVATE
                first == 169 && second == 254 -> HostClass.PRIVATE
                else -> HostClass.PUBLIC
            }
        }
    }
    if (host == "localhost" || host.endsWith(".localhost")) return HostClass.LOOPBACK
    val lanSuffixes = listOf(".local", ".lan", ".internal", ".home.arpa")
    if (lanSuffixes.any { host.endsWith(it) }) return HostClass.PRIVATE
    return HostClass.PUBLIC
}

fun httpLoginPolicy(url: String, requireHttps: Boolean): HttpLoginPolicy {
    val trimmed = url.trim()
    val uri = runCatching { java.net.URI(trimmed) }.getOrNull()
        ?: return HttpLoginPolicy.BLOCK
    val scheme = uri.scheme?.lowercase(Locale.US) ?: return HttpLoginPolicy.BLOCK
    if (scheme != "http" && scheme != "https") return HttpLoginPolicy.BLOCK
    if (uri.host.isNullOrBlank()) return HttpLoginPolicy.BLOCK
    if (scheme == "https") return HttpLoginPolicy.ALLOW
    if (classifyHost(trimmed) == HostClass.PUBLIC) {
        return if (requireHttps) HttpLoginPolicy.BLOCK else HttpLoginPolicy.ACKNOWLEDGE
    }
    return HttpLoginPolicy.ACKNOWLEDGE
}

private val USERINFO = Regex("""(?i)\b([a-z][a-z0-9+.-]*://)([^\s/@]+)@""")
private val HEADER = Regex(
    """(?i)(^|[\s{,\[(&])(proxy-authorization|set-cookie|authorization|cookie)([:=])[^\r\n]*""",
)
private val QUOTED = Regex(
    """(?i)(["'](?:u|t|s|password|token|salt|auth)["']\s*[:=]\s*)(["'])(?:(?!\2)[^\\\n]|\\.)*\2""",
)
private val SHORT_ASSIGN = Regex(
    """(?i)((?:^|[\s{,\[(&;?"'_])["']?(?:u|t|s)["']?\s*=\s*)([^\s&;,"'}\])]+)""",
)
private val WORD_ASSIGN = Regex(
    """(?i)((?:^|[\s{,\[(&;?"'_])["']?(?:password|token|salt|auth)["']?\s*[=:]\s*)([^\s&;,"'}\])]+)""",
)

/** Strips credential-shaped text before an error reaches the UI or logs. */
fun redactAuthInText(text: String): String {
    if (text.isEmpty()) return text
    var out = USERINFO.replace(text, "$1[redacted]@")
    out = HEADER.replace(out, "$1$2$3[redacted]")
    out = QUOTED.replace(out) { match ->
        val group = match.groups[1]?.value.orEmpty()
        val quote = match.groups[2]?.value.orEmpty()
        "$group$quote[redacted]$quote"
    }
    out = SHORT_ASSIGN.replace(out, "$1[redacted]")
    out = WORD_ASSIGN.replace(out, "$1[redacted]")
    return out
}

fun sanitizeErrorMessage(error: Throwable, fallback: String): String {
    val raw = when (error) {
        is FfiException.Failure -> error.detail
        else -> error.message.orEmpty()
    }
    if (raw.isBlank() || raw == "null" || raw == "undefined") return fallback
    return redactAuthInText(raw).ifBlank { fallback }
}
