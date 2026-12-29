package com.darkshadow.resonance.platform

import android.content.Context
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingWorkPolicy
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import androidx.work.workDataOf
import com.darkshadow.resonance.app.ResonanceApplication
import com.darkshadow.resonance.core.safeCoreErrorMessage
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import uniffi.resonance.DownloadPinKind
import uniffi.resonance.SnapshotDownloadState

private const val KEY_SERVER_ID = "server_id"
private const val KEY_PIN_KIND = "pin_kind"
private const val KEY_ENTITY_ID = "entity_id"

/** Schedules offline Downloads through WorkManager, honouring Wi-Fi-only (default ON). */
object DownloadScheduler {
    fun albumWorkName(serverId: String, albumId: String): String =
        "download-album-$serverId-$albumId"

    fun trackWorkName(serverId: String, trackId: String): String =
        "download-track-$serverId-$trackId"

    fun enqueueAlbum(context: Context, serverId: String, albumId: String) {
        enqueue(context, albumWorkName(serverId, albumId), serverId, DownloadPinKind.ALBUM, albumId)
    }

    fun enqueueTrack(context: Context, serverId: String, trackId: String) {
        enqueue(context, trackWorkName(serverId, trackId), serverId, DownloadPinKind.TRACK, trackId)
    }

    internal fun requiredNetworkType(wifiOnly: Boolean): NetworkType =
        if (wifiOnly) NetworkType.UNMETERED else NetworkType.CONNECTED

    private fun enqueue(
        context: Context,
        workName: String,
        serverId: String,
        pinKind: DownloadPinKind,
        entityId: String,
    ) {
        val app = context.applicationContext as? ResonanceApplication
        val wifiOnly = app?.coreClient?.library?.value?.wifiOnlyDownloads ?: true
        val request = OneTimeWorkRequestBuilder<DownloadWorker>()
            .setConstraints(
                Constraints.Builder()
                    .setRequiredNetworkType(requiredNetworkType(wifiOnly))
                    .build(),
            )
            .setInputData(
                workDataOf(
                    KEY_SERVER_ID to serverId,
                    KEY_PIN_KIND to pinKind.name,
                    KEY_ENTITY_ID to entityId,
                ),
            )
            .build()
        WorkManager.getInstance(context.applicationContext)
            .enqueueUniqueWork(workName, ExistingWorkPolicy.APPEND_OR_REPLACE, request)
    }

    internal fun serverId(input: androidx.work.Data): String? = input.getString(KEY_SERVER_ID)

    internal fun entityId(input: androidx.work.Data): String? = input.getString(KEY_ENTITY_ID)

    internal fun pinKind(input: androidx.work.Data): DownloadPinKind? =
        input.getString(KEY_PIN_KIND)?.let { name ->
            runCatching { DownloadPinKind.valueOf(name) }.getOrNull()
        }
}

class DownloadWorker(
    appContext: Context,
    params: WorkerParameters,
) : CoroutineWorker(appContext, params) {
    override suspend fun doWork(): Result = withContext(Dispatchers.IO) {
        val app = applicationContext as? ResonanceApplication
            ?: return@withContext Result.failure()
        val serverId = DownloadScheduler.serverId(inputData)
            ?: return@withContext Result.failure()
        val entityId = DownloadScheduler.entityId(inputData)
            ?: return@withContext Result.failure()
        val pinKind = DownloadScheduler.pinKind(inputData)
            ?: return@withContext Result.failure()
        try {
            val core = app.coreClient
            val trackIds = if (pinKind == DownloadPinKind.ALBUM) {
                core.albumTracks(serverId, entityId).map { it.id }
            } else {
                listOf(entityId)
            }
            val completed = app.coreClient.library.value?.downloads.orEmpty()
                .filter { it.state == SnapshotDownloadState.COMPLETE }
                .mapTo(HashSet()) { it.trackId }
            trackIds.forEach { trackId ->
                if (trackId in completed) return@forEach
                if (pinKind == DownloadPinKind.ALBUM) {
                    core.downloadTrack(serverId, trackId, DownloadPinKind.ALBUM, entityId)
                } else {
                    core.downloadTrack(serverId, trackId)
                }
            }
            Result.success()
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: Throwable) {
            if (runAttemptCount < 3) {
                Result.retry()
            } else {
                Result.failure(
                    workDataOf("error" to safeCoreErrorMessage(error, "download failed")),
                )
            }
        }
    }
}
