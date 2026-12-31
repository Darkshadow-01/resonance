package com.darkshadow.resonance.platform

import android.content.Context
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import org.json.JSONObject

enum class OnboardingStatus { PENDING, SKIPPED, COMPLETED }

enum class OnboardingStep { WELCOME, CONNECT, SYNC }

enum class OnboardingPath { DEMO, SERVER }

data class OnboardingState(
    val status: OnboardingStatus = OnboardingStatus.PENDING,
    val step: OnboardingStep = OnboardingStep.WELCOME,
    val path: OnboardingPath? = null,
    val tourPending: Boolean = false,
)

/**
 * Persisted Onboarding progress in SharedPreferences (mirrors desktop shell
 * state). No server URL or username is stored here; connection details live
 * in secure storage. Defaults are owned by the core's app_settings preferences.
 */
class OnboardingStore(
    context: Context,
    prefsName: String = PREFS_NAME,
) {
    private val persistence = PrefsState(
        context = context,
        prefsName = prefsName,
        key = KEY_STATE,
        label = "onboarding state",
        encode = ::encode,
        decode = ::decode,
    )
    private val _state = MutableStateFlow(persistence.load())
    val state: StateFlow<OnboardingState> = _state.asStateFlow()

    fun get(): OnboardingState = _state.value

    @Synchronized
    fun update(mutate: (OnboardingState) -> OnboardingState): OnboardingState {
        val next = mutate(_state.value)
        persistence.save(next)
        _state.value = next
        return next
    }

    fun skip(): OnboardingState = update { it.copy(status = OnboardingStatus.SKIPPED) }

    /** Finishing queues the guided-tour hook consumed by the tour feature (#17). */
    fun complete(): OnboardingState =
        update { it.copy(status = OnboardingStatus.COMPLETED, tourPending = true) }

    fun replay(): OnboardingState = update { OnboardingState() }

    /** #17 consumes this once when the main app mounts after completion. */
    fun consumeTourPending(): Boolean {
        if (!_state.value.tourPending) return false
        update { it.copy(tourPending = false) }
        return true
    }

    @Synchronized
    fun clear() {
        persistence.clear()
        _state.value = OnboardingState()
    }

    private fun encode(state: OnboardingState): JSONObject = JSONObject()
        .put("status", state.status.name.lowercase())
        .put("step", state.step.name.lowercase())
        .put("path", state.path?.name?.lowercase() ?: JSONObject.NULL)
        .put("tourPending", state.tourPending)

    private fun decode(raw: String?): OnboardingState {
        if (raw.isNullOrBlank()) return OnboardingState()
        return try {
            val json = JSONObject(raw)
            OnboardingState(
                status = enumOrNull<OnboardingStatus>(json.optString("status"))
                    ?: OnboardingStatus.PENDING,
                step = enumOrNull<OnboardingStep>(json.optString("step")) ?: OnboardingStep.WELCOME,
                path = enumOrNull<OnboardingPath>(json.optString("path")),
                tourPending = json.optBoolean("tourPending", false),
            )
        } catch (_: Exception) {
            OnboardingState()
        }
    }

    companion object {
        internal const val PREFS_NAME = "resonance_onboarding"
        internal const val KEY_STATE = "onboarding_state"
    }
}
