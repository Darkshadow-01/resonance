package com.darkshadow.resonance.platform

import android.content.Context
import org.json.JSONObject

/** JSON-over-SharedPreferences persistence shared by small state stores. */
internal class PrefsState<T>(
    context: Context,
    prefsName: String,
    private val key: String,
    private val label: String,
    private val encode: (T) -> JSONObject,
    private val decode: (String?) -> T,
) {
    private val prefs = context.applicationContext
        .getSharedPreferences(prefsName, Context.MODE_PRIVATE)

    fun load(): T = decode(prefs.getString(key, null))

    fun save(value: T) {
        val committed = prefs.edit().putString(key, encode(value).toString()).commit()
        check(committed) { "Unable to persist $label" }
    }

    fun clear() {
        prefs.edit().remove(key).commit()
    }
}

internal inline fun <reified T : Enum<T>> enumOrNull(value: String?): T? {
    if (value.isNullOrBlank()) return null
    return enumValues<T>().firstOrNull { it.name.equals(value, ignoreCase = true) }
}
