# 49 — Android: secure-storage keychain init fails, so logins are session-only

Type: bug
Status: needs-triage
Priority: P0
Owner: engineering-mobile-app-builder, security-secrets-credential-engineer
Blocked by: -

## Problem

Found on the first physical-device run (Samsung SM-M526B, API 33) and still open:

```
system keychain could not be written
```

`tauri-plugin-secure-storage` fails to initialise its Android store, so the saved
server list and the auth token fall back to memory and are lost on app restart —
**every Android user has to log in again every launch**. Desktop is unaffected
(the same code path uses the platform keychain there).

This is worse than a missing feature for a music client: it is the difference
between an app that remembers your library and one that asks for your password on
every cold start, and it is invisible until someone restarts the app on a device.

It is also a privacy-relevant failure and must not be "fixed" by writing the token
somewhere less protected — see the acknowledged-host and keychain-fail-closed
design in ticket 06.

## Files to change

TBD — starts as an investigation. Likely the plugin's Android backend
(`tauri-plugin-secure-storage` APK/JNI side) or its initialisation ordering
relative to the WebView/activity, plus wherever the app surfaces the failure
(`src/lib/services/auth.ts`, the keychain wrapper).

## Implementation approach

1. Read the plugin's Android implementation and find what actually fails: is it
   the `KeyStore`/`EncryptedSharedPreferences` handle, a missing
   `android:allowBackup`/alias, or a minSdk/API-level mismatch? The plugin does
   not surface a cause, so the first deliverable is the real error.
2. Decide, with evidence, between fixing the plugin's Android path, configuring it
   correctly, or using the platform `Keystore` directly behind the existing
   keychain wrapper (which is where it should live anyway if the plugin is a dead
   end).
3. Whatever is chosen, the **failure must remain fail-closed**: if the store
   cannot be written, the app keeps the session in memory and says so, rather than
   falling back to cleartext. Never write the token to a plain file.

## Evidence required

1. The underlying Android error (logcat or an instrumented probe), not just the
   plugin's message.
2. On-device proof: log in once, force-stop the app, relaunch → still logged in,
   library loads without re-entering credentials.
3. A test that the fail-closed path still holds when the store is unavailable
   (the existing `auth.ts` keychain-failure test extended to the Android case).
4. Recorded in `CI_AND_RELEASE.md` §7 alongside the other device gotchas.
