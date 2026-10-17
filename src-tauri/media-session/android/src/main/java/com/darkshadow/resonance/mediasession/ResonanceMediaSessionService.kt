package com.darkshadow.resonance.mediasession

import androidx.media3.session.MediaSession
import androidx.media3.session.MediaSessionService

/**
 * ADR-0006's [MediaSessionService], declared by this module's manifest.
 *
 * 19f-e-1 only has to make it exist and compile: nothing starts it, and it serves no
 * session. 19f-e-2 gives it a `Player` that is an adapter over the Rust engine (with the
 * queue forwarded down and `PlaybackState`/`MediaMetadata` mirrored back up), and
 * 19f-e-3 owns the foreground lifecycle that turns it into real background playback.
 *
 * Returning null is a legal answer to "which session serves this controller" — Media3
 * documents it for exactly this state — and it is the honest one while there is no
 * session to hand out.
 */
class ResonanceMediaSessionService : MediaSessionService() {
  override fun onGetSession(controllerInfo: MediaSession.ControllerInfo): MediaSession? = null
}
