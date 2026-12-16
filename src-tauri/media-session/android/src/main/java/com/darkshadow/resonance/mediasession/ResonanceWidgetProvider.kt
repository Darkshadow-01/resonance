package com.darkshadow.resonance.mediasession

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.os.Bundle
import android.widget.RemoteViews

/**
 * Two-size Amber-canon home-screen widget (4x1 compact and 4x2 expanded).
 * Forwards transport button presses into [MediaSessionBridge] and opens the app
 * when artwork or track metadata is tapped.
 */
class ResonanceWidgetProvider : AppWidgetProvider() {
    override fun onUpdate(
        context: Context,
        appWidgetManager: AppWidgetManager,
        appWidgetIds: IntArray,
    ) {
        val snapshot = MediaSessionBridge.snapshot
        for (appWidgetId in appWidgetIds) {
            val options = appWidgetManager.getAppWidgetOptions(appWidgetId)
            val views = buildRemoteViews(context, snapshot, options)
            appWidgetManager.updateAppWidget(appWidgetId, views)
        }
    }

    override fun onAppWidgetOptionsChanged(
        context: Context,
        appWidgetManager: AppWidgetManager,
        appWidgetId: Int,
        newOptions: Bundle,
    ) {
        val views = buildRemoteViews(context, MediaSessionBridge.snapshot, newOptions)
        appWidgetManager.updateAppWidget(appWidgetId, views)
    }

    override fun onReceive(context: Context, intent: Intent) {
        super.onReceive(context, intent)
        if (intent.action == ACTION_WIDGET_COMMAND) {
            val cmd = intent.getStringExtra(EXTRA_COMMAND) ?: return
            MediaSessionBridge.dispatchCommand(cmd)
        }
    }

    companion object {
        private const val ACTION_WIDGET_COMMAND = "com.darkshadow.resonance.mediasession.WIDGET_ACTION"
        private const val EXTRA_COMMAND = "command"

        internal fun updateAll(context: Context, snapshot: SessionSnapshotState) {
            val manager = AppWidgetManager.getInstance(context)
            val component = ComponentName(context, ResonanceWidgetProvider::class.java)
            val ids = manager.getAppWidgetIds(component)
            if (ids.isEmpty()) return
            for (id in ids) {
                val options = manager.getAppWidgetOptions(id)
                manager.updateAppWidget(id, buildRemoteViews(context, snapshot, options))
            }
        }

        private fun buildRemoteViews(
            context: Context,
            snapshot: SessionSnapshotState,
            options: Bundle?,
        ): RemoteViews {
            val minHeightDp = options?.getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_HEIGHT, 64) ?: 64
            val layoutId = if (minHeightDp >= 120) R.layout.widget_expanded else R.layout.widget_compact
            val views = RemoteViews(context.packageName, layoutId)

            val hasTrack = snapshot.trackId.isNotEmpty() || snapshot.title.isNotEmpty()
            views.setTextViewText(
                R.id.widget_title,
                if (hasTrack) snapshot.title else "Nothing playing"
            )
            views.setTextViewText(
                R.id.widget_artist,
                if (hasTrack) snapshot.artist.ifEmpty { snapshot.album.ifEmpty { "Resonance" } }
                else "Tap to open Resonance"
            )
            views.setTextViewText(
                R.id.widget_play_pause,
                if (snapshot.status == "playing") "Pause" else "Play"
            )

            views.setOnClickPendingIntent(R.id.widget_play_pause, commandIntent(context, "playPause", 1))
            views.setOnClickPendingIntent(R.id.widget_next, commandIntent(context, "next", 2))
            if (layoutId == R.layout.widget_expanded) {
                views.setOnClickPendingIntent(R.id.widget_prev, commandIntent(context, "previous", 3))
            }

            val launchIntent = context.packageManager.getLaunchIntentForPackage(context.packageName)
            if (launchIntent != null) {
                val pi = PendingIntent.getActivity(
                    context,
                    0,
                    launchIntent,
                    PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
                )
                views.setOnClickPendingIntent(R.id.widget_meta_container, pi)
            }

            return views
        }

        private fun commandIntent(context: Context, command: String, requestCode: Int): PendingIntent {
            val intent = Intent(context, ResonanceWidgetProvider::class.java).apply {
                action = ACTION_WIDGET_COMMAND
                putExtra(EXTRA_COMMAND, command)
            }
            return PendingIntent.getBroadcast(
                context,
                requestCode,
                intent,
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
            )
        }
    }
}
