package com.darkshadow.resonance.platform

import android.content.Context
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import org.json.JSONObject

enum class TourStatus { IDLE, ACTIVE, PAUSED, SKIPPED, COMPLETED }

data class TourState(
    val status: TourStatus = TourStatus.IDLE,
    val stepIndex: Int = 0,
)

data class TourStep(
    val id: String,
    val area: String,
    val title: String,
    val body: String,
    val prompt: String,
    val targetKey: String,
)

val TOUR_STEPS: List<TourStep> = listOf(
    TourStep(
        id = "library",
        area = "Library",
        title = "Your library, indexed locally",
        body = "Albums, artists, playlists and folders live in your Synced catalog, so browsing " +
            "stays instant — even when the network drops.",
        prompt = "Tap Library in the bottom bar to open your collection.",
        targetKey = "nav-library",
    ),
    TourStep(
        id = "navigation",
        area = "Navigation",
        title = "Move around quickly",
        body = "The bottom bar takes you between Library, Player, EQ and Settings. Everything " +
            "stays one tap away.",
        prompt = "Tap Player in the bottom bar to open the player.",
        targetKey = "nav-player",
    ),
    TourStep(
        id = "player",
        area = "Player",
        title = "The player stays with you",
        body = "Play or pause, skip tracks, seek and pick your output. The mini player keeps " +
            "playback within reach while you browse.",
        prompt = "Tap Play or Pause on the Player tab to try it, or Continue.",
        targetKey = "player-play",
    ),
    TourStep(
        id = "queue",
        area = "Queue",
        title = "Know what's playing next",
        body = "The queue shows upcoming tracks and lets you reorder or remove them. Open it " +
            "on the Player tab.",
        prompt = "Use Up or Remove on a queued track to change what plays next, or Continue.",
        targetKey = "player-queue",
    ),
    TourStep(
        id = "settings",
        area = "Settings",
        title = "Make Resonance yours",
        body = "Audio quality, downloads, cache, privacy and your offline-first defaults live in " +
            "Settings. You can replay this tour there any time.",
        prompt = "Tap Settings in the bottom bar to tune the app — and replay this tour later.",
        targetKey = "nav-settings",
    ),
)

/**
 * Persisted guided tour progress in SharedPreferences (mirrors desktop's tour store).
 */
class TourStore(
    context: Context,
    prefsName: String = PREFS_NAME,
) {
    private val prefs = context.applicationContext
        .getSharedPreferences(prefsName, Context.MODE_PRIVATE)
    private val _state = MutableStateFlow(decode(prefs.getString(KEY_STATE, null)))
    val state: StateFlow<TourState> = _state.asStateFlow()

    fun get(): TourState = _state.value

    @Synchronized
    fun update(mutate: (TourState) -> TourState): TourState {
        val next = mutate(_state.value)
        val committed = prefs.edit().putString(KEY_STATE, encode(next).toString()).commit()
        check(committed) { "Unable to persist tour state" }
        _state.value = next
        return next
    }

    /** Starts (or restarts) the tour from the first step. */
    fun replay(): TourState = update { TourState(TourStatus.ACTIVE, 0) }

    /** Advances one step; completing the last step finishes the tour. */
    fun advance(): TourState = update { state ->
        if (state.status != TourStatus.ACTIVE) return@update state
        if (state.stepIndex >= TOUR_STEPS.lastIndex) {
            state.copy(status = TourStatus.COMPLETED)
        } else {
            state.copy(stepIndex = state.stepIndex + 1)
        }
    }

    fun pause(): TourState = update { state ->
        if (state.status != TourStatus.ACTIVE) return@update state
        state.copy(status = TourStatus.PAUSED)
    }

    /** Resumes a paused or skipped tour at its saved step. */
    fun resume(): TourState = update { state ->
        if (state.status != TourStatus.PAUSED && state.status != TourStatus.SKIPPED) {
            return@update state
        }
        state.copy(status = TourStatus.ACTIVE)
    }

    /** Hides the tour but keeps the current step for a later resume. */
    fun skip(): TourState = update { state ->
        if (state.status != TourStatus.ACTIVE && state.status != TourStatus.PAUSED) {
            return@update state
        }
        state.copy(status = TourStatus.SKIPPED)
    }

    @Synchronized
    fun clear() {
        prefs.edit().remove(KEY_STATE).commit()
        _state.value = TourState()
    }

    private fun encode(state: TourState): JSONObject = JSONObject()
        .put("status", state.status.name.lowercase())
        .put("stepIndex", state.stepIndex)

    private fun decode(raw: String?): TourState {
        if (raw.isNullOrBlank()) return TourState()
        return try {
            val json = JSONObject(raw)
            val status = enumOrNull<TourStatus>(json.optString("status")) ?: TourStatus.IDLE
            val index = json.optInt("stepIndex", 0)
            TourState(
                status = status,
                stepIndex = if (index in TOUR_STEPS.indices) index else 0,
            )
        } catch (_: Exception) {
            TourState()
        }
    }

    private inline fun <reified T : Enum<T>> enumOrNull(value: String?): T? {
        if (value.isNullOrBlank()) return null
        return enumValues<T>().firstOrNull { it.name.equals(value, ignoreCase = true) }
    }

    companion object {
        internal const val PREFS_NAME = "resonance_tour"
        internal const val KEY_STATE = "tour_state"
    }
}
