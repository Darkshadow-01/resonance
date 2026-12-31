package com.darkshadow.resonance.features

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.Star
import androidx.compose.material3.Button
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import coil3.compose.AsyncImage
import coil3.request.ImageRequest
import coil3.request.allowHardware
import coil3.size.Precision
import com.darkshadow.resonance.core.AlbumPager
import com.darkshadow.resonance.core.CoreClient
import com.darkshadow.resonance.core.safeCoreErrorMessage
import com.darkshadow.resonance.platform.DownloadScheduler
import com.darkshadow.resonance.platform.LoginLockoutStore
import com.darkshadow.resonance.platform.ServerCredentialStore
import com.darkshadow.resonance.ui.icons.ResonanceIcons
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.resonance.AlbumCardDto
import uniffi.resonance.DownloadPinKind
import uniffi.resonance.LocalSearchResults
import uniffi.resonance.SnapshotDownloadState
import uniffi.resonance.SnapshotReplayGainMode
import uniffi.resonance.SnapshotSyncPhase
import uniffi.resonance.StreamQuality
import uniffi.resonance.TrackDto
import java.security.SecureRandom

/**
 * LibraryFeature: server setup + keyset-paged SQLite album grid with Coil 3
 * exact-size hardware cover decoding. Never loads full catalog lists into heap.
 */
@Composable
fun LibraryFeatureScreen(
    core: CoreClient,
    credentialStore: ServerCredentialStore,
    isOnline: Boolean = true,
) {
    val library by core.library.collectAsState()
    val credentialError by core.credentialError.collectAsState()
    val scope = rememberCoroutineScope()
    val context = LocalContext.current
    val lockoutStore = remember(context) { LoginLockoutStore(context) }

    var showSetup by remember { mutableStateOf(false) }
    var serverUrl by remember { mutableStateOf("") }
    var username by remember { mutableStateOf("") }
    var password by remember { mutableStateOf("") }
    var allowInsecureAck by remember { mutableStateOf(false) }
    var lockoutMessage by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }
    var errorMessage by remember { mutableStateOf<String?>(null) }
    var selectedAlbum by remember { mutableStateOf<AlbumCardDto?>(null) }
    var albumTracks by remember { mutableStateOf<List<TrackDto>>(emptyList()) }
    var loadingTracks by remember { mutableStateOf(false) }
    var trackError by remember { mutableStateOf<String?>(null) }
    var editingCap by remember { mutableStateOf(false) }
    var capGbInput by remember { mutableStateOf("") }
    var searchQuery by remember { mutableStateOf("") }
    var searchResults by remember { mutableStateOf<LocalSearchResults?>(null) }
    var searchLoading by remember { mutableStateOf(false) }

    val activeServerId = library?.activeServerId
    val downloads = library?.downloads.orEmpty()
    fun isTrackDownloaded(trackId: String): Boolean =
        downloads.any { it.trackId == trackId && it.state == SnapshotDownloadState.COMPLETE }
    val syncing = library?.syncing == true
    val storageUsedBytes = downloads
        .filter { it.state == SnapshotDownloadState.COMPLETE }
        .sumOf { it.downloadedBytes.toLong() }
        .toULong()
    val storageCapBytes = library?.downloadStorageCapBytes ?: 0UL

    val connectAndSync: () -> Unit = {
        if (!busy) {
            val url = serverUrl.trim()
            val user = username.trim()
            val secret = password
            val cleartext = url.startsWith("http://", ignoreCase = true)
            when {
                url.isEmpty() || user.isEmpty() || secret.isEmpty() -> {
                    errorMessage = "Enter server URL, username, and password."
                }
                cleartext && !allowInsecureAck -> {
                    errorMessage = "Confirm cleartext HTTP permission for this server first."
                }
                else -> {
                    busy = true
                    errorMessage = null
                    lockoutMessage = null
                    scope.launch {
                        val outcome = runCatching {
                            withContext(Dispatchers.IO) {
                                val remaining = lockoutStore.remainingLockoutMs(url)
                                if (remaining > 0L) {
                                    throw LoginLockedOutException(remaining)
                                }
                                try {
                                    val credentials = core.connectServerWithInsecure(
                                        url,
                                        user,
                                        secret,
                                        randomSalt(),
                                        allowInsecure = cleartext,
                                    )
                                    lockoutStore.clear(url)
                                    core.reportCredentialError(null)
                                    credentialStore.save(credentials)
                                    core.startLibrarySync(credentials)
                                } catch (error: Throwable) {
                                    lockoutStore.recordFailure(url)
                                    throw error
                                }
                            }
                        }
                        busy = false
                        outcome.onSuccess {
                            password = ""
                            allowInsecureAck = false
                            showSetup = false
                            errorMessage = null
                            lockoutMessage = null
                        }.onFailure { error ->
                            if (error is LoginLockedOutException) {
                                errorMessage = "Too many failed attempts. Try again in ${(error.remainingMs + 999L) / 1000L}s."
                            } else {
                                errorMessage = safeCoreErrorMessage(
                                    error,
                                    "Unable to connect. Check the server URL and credentials.",
                                )
                                val remaining = lockoutStore.remainingLockoutMs(url)
                                if (remaining > 0L) {
                                    lockoutMessage = "Too many failed attempts. Try again in ${(remaining + 999L) / 1000L}s."
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    val retrySync: () -> Unit = {
        if (!busy) {
            busy = true
            errorMessage = null
            scope.launch {
                val outcome = runCatching {
                    withContext(Dispatchers.IO) {
                        val credentials = credentialStore.load()
                            ?: throw IllegalStateException("No stored server credentials")
                        core.startLibrarySync(credentials)
                    }
                }
                busy = false
                outcome.onFailure { error ->
                    errorMessage = safeCoreErrorMessage(
                        error,
                        "Unable to start library sync. Stored credentials may need to be re-entered.",
                    )
                }
            }
        }
    }

    val openAlbum: (AlbumCardDto) -> Unit = { album ->
        val serverId = activeServerId
        if (serverId != null) {
            selectedAlbum = album
            albumTracks = emptyList()
            loadingTracks = true
            trackError = null
            scope.launch {
                val outcome = runCatching {
                    withContext(Dispatchers.IO) { core.albumTracks(serverId, album.id) }
                }
                loadingTracks = false
                outcome.onSuccess { albumTracks = it }.onFailure { error ->
                    trackError = safeCoreErrorMessage(error, "Unable to load album tracks.")
                }
            }
        }
    }

    val playTrack: (List<TrackDto>, Int) -> Unit = { tracks, startIndex ->
        val serverId = activeServerId
        if (serverId != null) {
            val queue = if (isOnline) tracks else tracks.filter { isTrackDownloaded(it.id) }
            if (queue.isEmpty()) {
                trackError = "Unavailable offline — download tracks while online to play."
            } else {
                val selectedId = tracks.getOrNull(startIndex)?.id
                val selectedIndex = queue.indexOfFirst { it.id == selectedId }.let { index ->
                    if (index >= 0) index else 0
                }
                val quality = library?.streamQuality ?: StreamQuality.Original
                val replayGainMode = library?.replayGainMode ?: SnapshotReplayGainMode.ALBUM
                trackError = null
                scope.launch {
                    val outcome = runCatching {
                        withContext(Dispatchers.IO) {
                            core.playTracks(
                                serverId,
                                queue.map { it.id },
                                selectedIndex,
                                quality,
                                replayGainMode,
                            )
                        }
                    }
                    outcome.onFailure { error ->
                        trackError = safeCoreErrorMessage(error, "Unable to start playback.")
                    }
                }
            }
        }
    }

    LaunchedEffect(searchQuery, activeServerId) {
        val serverId = activeServerId
        val query = searchQuery.trim()
        if (serverId == null || query.isEmpty()) {
            searchResults = null
            searchLoading = false
            return@LaunchedEffect
        }
        searchLoading = true
        val outcome = runCatching {
            withContext(Dispatchers.IO) { core.searchLocal(serverId, query, 50) }
        }
        searchLoading = false
        outcome.onSuccess { searchResults = it }.onFailure { error ->
            searchResults = null
            trackError = safeCoreErrorMessage(error, "Unable to search synced catalog.")
        }
    }

    Column(modifier = Modifier.fillMaxSize()) {
        credentialError?.let { message ->
            Text(
                text = message,
                color = MaterialTheme.colorScheme.error,
                style = MaterialTheme.typography.bodySmall,
                modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
            )
        }
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 16.dp, vertical = 10.dp),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = "Library",
                    style = MaterialTheme.typography.headlineSmall,
                    modifier = Modifier.semantics { heading() },
                )
                Text(
                    text = "${library?.albumCount ?: 0UL} albums · ${library?.trackCount ?: 0UL} tracks · ${library?.downloadCount ?: 0UL} offline",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                if (library?.cleartextHttp == true) {
                    Text(
                        text = "Cleartext HTTP active for this local server",
                        style = MaterialTheme.typography.labelSmall,
                        color = MaterialTheme.colorScheme.error,
                    )
                }
            }
            if (activeServerId != null && !showSetup) {
                TextButton(
                    onClick = {
                        showSetup = true
                        errorMessage = null
                    },
                    enabled = !syncing,
                ) {
                    Text("Server")
                }
            }
        }

        if (activeServerId != null && !showSetup) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 16.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Text(
                    text = "Offline storage: ${formatBytes(storageUsedBytes)} / ${formatBytes(storageCapBytes)}",
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.weight(1f),
                )
                TextButton(onClick = {
                    trackError = null
                    capGbInput = "%.1f".format(storageCapBytes.toDouble() / (1024.0 * 1024.0 * 1024.0))
                    editingCap = !editingCap
                }) {
                    Text(if (editingCap) "Cancel" else "Change cap")
                }
            }
            if (editingCap) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 16.dp, vertical = 4.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    OutlinedTextField(
                        value = capGbInput,
                        onValueChange = { capGbInput = it },
                        label = { Text("Download cap (GB)") },
                        singleLine = true,
                        modifier = Modifier.weight(1f),
                    )
                    Button(
                        onClick = {
                            val gb = capGbInput.trim().toDoubleOrNull()
                            if (gb == null || !gb.isFinite() || gb < 1.0 || gb > MAX_CAP_GB) {
                                trackError = "Enter a download cap between 1 and 100 GB."
                            } else {
                                val bytes = (gb * 1024.0 * 1024.0 * 1024.0).toULong()
                                trackError = null
                                scope.launch {
                                    val outcome = runCatching {
                                        withContext(Dispatchers.IO) {
                                            core.setDownloadStorageCapBytes(bytes)
                                        }
                                    }
                                    outcome.onSuccess {
                                        editingCap = false
                                    }.onFailure { error ->
                                        trackError = safeCoreErrorMessage(
                                            error,
                                            "Unable to update download cap.",
                                        )
                                    }
                                }
                            }
                        },
                    ) {
                        Text("Save")
                    }
                }
            }
        }

        if (showSetup || activeServerId == null) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 16.dp, vertical = 8.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Text(
                    text = "Connect OpenSubsonic server",
                    style = MaterialTheme.typography.titleMedium,
                    modifier = Modifier.semantics { heading() },
                )
                OutlinedTextField(
                    value = serverUrl,
                    onValueChange = { serverUrl = it },
                    label = { Text("Server URL") },
                    singleLine = true,
                    enabled = !busy,
                    modifier = Modifier.fillMaxWidth(),
                )
                OutlinedTextField(
                    value = username,
                    onValueChange = { username = it },
                    label = { Text("Username") },
                    singleLine = true,
                    enabled = !busy,
                    modifier = Modifier.fillMaxWidth(),
                )
                OutlinedTextField(
                    value = password,
                    onValueChange = { password = it },
                    label = { Text("Password") },
                    singleLine = true,
                    enabled = !busy,
                    visualTransformation = PasswordVisualTransformation(),
                    modifier = Modifier.fillMaxWidth(),
                )
                Text(
                    text = "Credentials are stored only in Android Keystore-encrypted storage.",
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                if (serverUrl.trim().startsWith("http://", ignoreCase = true)) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(4.dp),
                    ) {
                        Checkbox(
                            checked = allowInsecureAck,
                            onCheckedChange = { allowInsecureAck = it },
                            enabled = !busy,
                        )
                        Text(
                            text = "Allow cleartext HTTP for this server (one-time per-server permission)",
                            style = MaterialTheme.typography.labelSmall,
                            modifier = Modifier.weight(1f),
                        )
                    }
                    Text(
                        text = if (library?.requireHttps == false) {
                            "Public HTTP servers require this acknowledgement while Require HTTPS is off."
                        } else {
                            "Public HTTP servers are refused while Require HTTPS is on; use HTTPS for remote servers."
                        },
                        style = MaterialTheme.typography.labelSmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                lockoutMessage?.let { message ->
                    Text(
                        text = message,
                        color = MaterialTheme.colorScheme.error,
                        style = MaterialTheme.typography.bodySmall,
                    )
                }
                errorMessage?.let { message ->
                    Text(
                        text = message,
                        color = MaterialTheme.colorScheme.error,
                        style = MaterialTheme.typography.bodySmall,
                        modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
                    )
                }
                Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    Button(onClick = connectAndSync, enabled = !busy) {
                        Text(if (busy) "Connecting…" else "Connect & sync")
                    }
                    if (activeServerId != null) {
                        TextButton(
                            onClick = {
                                showSetup = false
                                password = ""
                                errorMessage = null
                            },
                            enabled = !busy,
                        ) {
                            Text("Cancel")
                        }
                    }
                }
            }
        } else {
            errorMessage?.let { message ->
                Text(
                    text = message,
                    color = MaterialTheme.colorScheme.error,
                    style = MaterialTheme.typography.bodySmall,
                    modifier = Modifier.padding(horizontal = 16.dp, vertical = 4.dp),
                )
            }
            if (syncing) {
                SyncProgress(
                    library?.syncPhase ?: SnapshotSyncPhase.IDLE,
                    library?.syncCompleted ?: 0UL,
                    library?.syncTotal ?: 0UL,
                )
            } else if (library?.syncPhase == SnapshotSyncPhase.FAILED) {
                SyncFailure(library?.syncError, busy, onRetry = retrySync)
            }

            val serverId = activeServerId
            val outboxPending = library?.outboxPending ?: 0UL
            val outboxFailed = library?.outboxFailed ?: 0UL
            val outboxFlushing = library?.outboxFlushing == true
            val outboxError = library?.outboxLastError
            if (outboxFailed > 0UL || outboxPending > 0UL) {
                val label = if (outboxFailed > 0UL) {
                    "$outboxFailed mutation(s) failed: ${outboxError ?: "conflict"}"
                } else if (outboxFlushing) {
                    "Syncing $outboxPending change(s)…"
                } else {
                    "$outboxPending change(s) pending sync"
                }
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 16.dp, vertical = 4.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Text(
                        text = label,
                        color = if (outboxFailed > 0UL) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurfaceVariant,
                        style = MaterialTheme.typography.bodySmall,
                        modifier = Modifier.weight(1f),
                    )
                    TextButton(
                        onClick = {
                            scope.launch {
                                runCatching {
                                    withContext(Dispatchers.IO) {
                                        if (outboxFailed > 0UL) {
                                            core.retryFailedMutations(serverId)
                                        }
                                        core.flushOutbox(serverId)
                                    }
                                }.onFailure { error ->
                                    trackError = safeCoreErrorMessage(error, "Unable to sync changes.")
                                }
                            }
                        },
                    ) {
                        Text(if (outboxFailed > 0UL) "Retry" else "Sync now")
                    }
                }
            }
            if (selectedAlbum == null) {
                OutlinedTextField(
                    value = searchQuery,
                    onValueChange = {
                        searchQuery = it
                        trackError = null
                    },
                    label = { Text("Search synced catalog") },
                    leadingIcon = { Icon(Icons.Filled.Search, contentDescription = null) },
                    trailingIcon = if (searchQuery.isNotBlank()) {
                        {
                            IconButton(
                                onClick = {
                                    searchQuery = ""
                                    trackError = null
                                },
                            ) {
                                Icon(Icons.Filled.Close, contentDescription = "Clear search")
                            }
                        }
                    } else {
                        null
                    },
                    singleLine = true,
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 16.dp, vertical = 4.dp),
                )
            }
            val pager = remember(serverId) {
                AlbumPager(core, serverId, AlbumPager.DEFAULT_PAGE_SIZE)
            }
            val pagerState by pager.state.collectAsState()
            val albumCount = library?.albumCount ?: 0UL

            LaunchedEffect(pager, albumCount, syncing) {
                if (!syncing && albumCount > 0UL) {
                    pager.refresh()
                }
            }

            val gridState = rememberLazyGridState()
            LaunchedEffect(pager, gridState) {
                snapshotFlow {
                    val info = gridState.layoutInfo
                    val total = info.totalItemsCount
                    val lastVisible = info.visibleItemsInfo.lastOrNull()?.index ?: -1
                    total > 0 && lastVisible >= total - 6
                }
                    .distinctUntilChanged()
                    .collect { nearEnd ->
                        if (nearEnd) pager.loadNextPage()
                    }
            }

            val album = selectedAlbum
            if (album != null) {
                val albumDownloads = albumTracks.mapNotNull { track ->
                    downloads.firstOrNull { it.trackId == track.id }
                }
                val albumComplete = albumDownloads.count { it.state == SnapshotDownloadState.COMPLETE }
                val albumActive = albumDownloads.any {
                    it.state == SnapshotDownloadState.QUEUED ||
                        it.state == SnapshotDownloadState.DOWNLOADING
                }
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .weight(1f)
                        .padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        TextButton(onClick = {
                            selectedAlbum = null
                            albumTracks = emptyList()
                            trackError = null
                        }) {
                            Text("Back")
                        }
                        Column(modifier = Modifier.weight(1f)) {
                            Text(text = album.name, style = MaterialTheme.typography.titleMedium)
                            Text(
                                text = "${album.trackCount} tracks · ${
                                    streamQualityLabel(library?.streamQuality ?: StreamQuality.Original)
                                }",
                                style = MaterialTheme.typography.labelSmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    }
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        TextButton(
                            onClick = {
                                DownloadScheduler.enqueueAlbum(
                                    context,
                                    serverId,
                                    album.id,
                                )
                            },
                            enabled = albumTracks.isNotEmpty() && !albumActive && isOnline,
                        ) {
                            Text("Download album")
                        }
                        if (albumDownloads.isNotEmpty()) {
                            Text(
                                text = if (albumActive) {
                                    "Downloading $albumComplete/${albumTracks.size}"
                                } else {
                                    "$albumComplete/${albumTracks.size} downloaded"
                                },
                                style = MaterialTheme.typography.labelSmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                modifier = Modifier.weight(1f),
                            )
                        }
                        if (albumDownloads.any { it.pinned }) {
                            TextButton(
                                enabled = !albumActive,
                                onClick = {
                                    trackError = null
                                    scope.launch {
                                        runCatching {
                                            withContext(Dispatchers.IO) {
                                                core.deleteDownloadEntity(
                                                    serverId,
                                                    DownloadPinKind.ALBUM,
                                                    album.id,
                                                )
                                            }
                                        }.onFailure { error ->
                                            trackError = safeCoreErrorMessage(
                                                error,
                                                "Unable to delete album downloads.",
                                            )
                                        }
                                    }
                                },
                            ) {
                                Text("Delete album")
                            }
                        }
                    }
                    trackError?.let { message ->
                        Text(
                            text = message,
                            color = MaterialTheme.colorScheme.error,
                            style = MaterialTheme.typography.bodySmall,
                            modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
                        )
                    }
                    if (loadingTracks) {
                        Box(
                            modifier = Modifier.fillMaxWidth(),
                            contentAlignment = Alignment.Center,
                        ) {
                            CircularProgressIndicator(
                                modifier = Modifier.semantics {
                                    contentDescription = "Loading album tracks"
                                },
                            )
                        }
                    } else {
                        LazyColumn(
                            modifier = Modifier.fillMaxWidth().weight(1f),
                            verticalArrangement = Arrangement.spacedBy(4.dp),
                        ) {
                            itemsIndexed(albumTracks, key = { _, track -> track.id }) { index, track ->
                                val item = downloads.firstOrNull { it.trackId == track.id }
                                val downloaded = item?.state == SnapshotDownloadState.COMPLETE
                                val unavailableOffline = !isOnline && !downloaded
                                Row(
                                    modifier = Modifier.fillMaxWidth(),
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                                ) {
                                    Column(
                                        modifier = Modifier
                                            .weight(1f)
                                            .heightIn(min = 48.dp)
                                            .clickable(
                                                enabled = !unavailableOffline,
                                                role = Role.Button,
                                            ) {
                                                playTrack(albumTracks, index)
                                            }
                                            .padding(vertical = 10.dp),
                                    ) {
                                        Text(
                                            text = track.title,
                                            style = MaterialTheme.typography.bodyLarge,
                                        )
                                        Text(
                                            text = "${track.artist} · ${track.codec}",
                                            style = MaterialTheme.typography.labelSmall,
                                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                                        )
                                    }
                                    TextButton(
                                        onClick = {
                                            scope.launch {
                                                runCatching {
                                                    withContext(Dispatchers.IO) {
                                                        core.setTrackStarred(
                                                            serverId,
                                                            track.id,
                                                            !track.starred,
                                                        )
                                                    }
                                                }.onSuccess {
                                                    runCatching {
                                                        withContext(Dispatchers.IO) {
                                                            albumTracks = core.albumTracks(serverId, album.id)
                                                        }
                                                    }
                                                }.onFailure { error ->
                                                    trackError = safeCoreErrorMessage(
                                                        error,
                                                        "Unable to update star.",
                                                    )
                                                }
                                            }
                                        },
                                        modifier = Modifier.semantics {
                                            contentDescription = if (track.starred) {
                                                "Unstar ${track.title}"
                                            } else {
                                                "Star ${track.title}"
                                            }
                                        },
                                    ) {
                                        Icon(
                                            imageVector = if (track.starred) {
                                                Icons.Filled.Star
                                            } else {
                                                ResonanceIcons.StarBorder
                                            },
                                            contentDescription = null,
                                        )
                                    }
                                    TextButton(
                                        modifier = Modifier.semantics {
                                            contentDescription =
                                                "Rate ${track.title}, current rating ${track.rating} of 5"
                                        },
                                        onClick = {
                                            val nextRating = if (track.rating.toInt() >= 5) {
                                                0
                                            } else {
                                                track.rating.toInt() + 1
                                            }
                                            scope.launch {
                                                runCatching {
                                                    withContext(Dispatchers.IO) {
                                                        core.setTrackRating(
                                                            serverId,
                                                            track.id,
                                                            nextRating,
                                                        )
                                                    }
                                                }.onSuccess {
                                                    runCatching {
                                                        withContext(Dispatchers.IO) {
                                                            albumTracks = core.albumTracks(serverId, album.id)
                                                        }
                                                    }
                                                }.onFailure { error ->
                                                    trackError = safeCoreErrorMessage(
                                                        error,
                                                        "Unable to update rating.",
                                                    )
                                                }
                                            }
                                        },
                                    ) {
                                        Text("${track.rating}/5")
                                    }
                                    if (unavailableOffline) {
                                        Text(
                                            text = "Unavailable offline",
                                            style = MaterialTheme.typography.labelSmall,
                                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                                        )
                                    } else {
                                        when {
                                            item == null || item.state == SnapshotDownloadState.FAILED -> {
                                                TextButton(
                                                    onClick = {
                                                        DownloadScheduler.enqueueTrack(
                                                            context,
                                                            serverId,
                                                            track.id,
                                                        )
                                                    },
                                                ) {
                                                    Text(if (item == null) "Download" else "Retry")
                                                }
                                            }
                                            item.state == SnapshotDownloadState.QUEUED -> {
                                                Text(
                                                    text = "Queued",
                                                    style = MaterialTheme.typography.labelSmall,
                                                )
                                            }
                                            item.state == SnapshotDownloadState.DOWNLOADING -> {
                                                val expected = item.expectedBytes
                                                val label = if (expected != null && expected > 0UL) {
                                                    "Downloading ${formatBytes(item.downloadedBytes)} / ${formatBytes(expected)}"
                                                } else {
                                                    "Downloading ${formatBytes(item.downloadedBytes)}"
                                                }
                                                Text(
                                                    text = label,
                                                    style = MaterialTheme.typography.labelSmall,
                                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                                )
                                            }
                                            item.pinned -> {
                                                Text(
                                                    text = "Downloaded · pinned",
                                                    style = MaterialTheme.typography.labelSmall,
                                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                                )
                                            }
                                            else -> {
                                                Text(
                                                    text = "Downloaded",
                                                    style = MaterialTheme.typography.labelSmall,
                                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                                )
                                                TextButton(
                                                    onClick = {
                                                        trackError = null
                                                        scope.launch {
                                                            runCatching {
                                                                withContext(Dispatchers.IO) {
                                                                    core.deleteDownload(
                                                                        serverId,
                                                                        track.id,
                                                                    )
                                                                }
                                                            }.onFailure { error ->
                                                                trackError = safeCoreErrorMessage(
                                                                    error,
                                                                    "Unable to delete download.",
                                                                )
                                                            }
                                                        }
                                                    },
                                                ) {
                                                    Text("Delete")
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            } else if (searchQuery.isNotBlank()) {
                val results = searchResults
                if (searchLoading && results == null) {
                    Box(
                        modifier = Modifier
                            .fillMaxWidth()
                            .weight(1f),
                        contentAlignment = Alignment.Center,
                    ) {
                        CircularProgressIndicator(
                            modifier = Modifier.semantics {
                                contentDescription = "Searching synced catalog"
                            },
                        )
                    }
                } else if (results != null) {
                    if (results.albums.isEmpty() && results.tracks.isEmpty()) {
                        Text(
                            text = "No results in synced catalog.",
                            style = MaterialTheme.typography.bodyMedium,
                            modifier = Modifier.padding(16.dp),
                        )
                    } else {
                        LazyColumn(
                            modifier = Modifier
                                .fillMaxWidth()
                                .weight(1f)
                                .padding(horizontal = 16.dp),
                            verticalArrangement = Arrangement.spacedBy(4.dp),
                        ) {
                            if (results.albums.isNotEmpty()) {
                                item(key = "search-albums-header") {
                                    Text(
                                        text = "Albums",
                                        style = MaterialTheme.typography.titleSmall,
                                        modifier = Modifier
                                            .padding(vertical = 6.dp)
                                            .semantics { heading() },
                                    )
                                }
                                items(results.albums, key = { "s-album-${it.id}" }) { resultAlbum ->
                                    Column(
                                        modifier = Modifier
                                            .fillMaxWidth()
                                            .heightIn(min = 48.dp)
                                            .clickable(role = Role.Button) { openAlbum(resultAlbum) }
                                            .padding(vertical = 8.dp),
                                    ) {
                                        Text(resultAlbum.name, style = MaterialTheme.typography.bodyLarge)
                                        Text(
                                            text = resultAlbum.artist,
                                            style = MaterialTheme.typography.labelSmall,
                                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                                        )
                                    }
                                }
                            }
                            if (results.tracks.isNotEmpty()) {
                                item(key = "search-tracks-header") {
                                    Text(
                                        text = "Tracks",
                                        style = MaterialTheme.typography.titleSmall,
                                        modifier = Modifier
                                            .padding(vertical = 6.dp)
                                            .semantics { heading() },
                                    )
                                }
                                items(results.tracks, key = { "s-track-${it.id}" }) { resultTrack ->
                                    val downloaded = isTrackDownloaded(resultTrack.id)
                                    val unavailableOffline = !isOnline && !downloaded
                                    Row(
                                        modifier = Modifier.fillMaxWidth(),
                                        verticalAlignment = Alignment.CenterVertically,
                                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                                    ) {
                                        Column(
                                            modifier = Modifier
                                                .weight(1f)
                                                .heightIn(min = 48.dp)
                                                .clickable(
                                                    enabled = !unavailableOffline,
                                                    role = Role.Button,
                                                ) {
                                                    playTrack(listOf(resultTrack), 0)
                                                }
                                                .padding(vertical = 8.dp),
                                        ) {
                                            Text(resultTrack.title, style = MaterialTheme.typography.bodyLarge)
                                            Text(
                                                text = "${resultTrack.artist} · ${resultTrack.album}",
                                                style = MaterialTheme.typography.labelSmall,
                                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                            )
                                        }
                                        if (unavailableOffline) {
                                            Text(
                                                text = "Unavailable offline",
                                                style = MaterialTheme.typography.labelSmall,
                                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                            )
                                        } else if (downloaded) {
                                            Text(
                                                text = "Downloaded",
                                                style = MaterialTheme.typography.labelSmall,
                                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                            )
                                        } else {
                                            TextButton(
                                                onClick = {
                                                    DownloadScheduler.enqueueTrack(
                                                        context,
                                                        serverId,
                                                        resultTrack.id,
                                                    )
                                                },
                                            ) {
                                                Text("Download")
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            } else {
                when {
                    albumCount == 0UL && !syncing -> {
                        Text(
                            text = "No albums synced yet.",
                            style = MaterialTheme.typography.bodyMedium,
                            modifier = Modifier.padding(16.dp),
                        )
                    }
                    pagerState.initialLoading && pagerState.items.isEmpty() -> {
                        Box(
                            modifier = Modifier
                                .fillMaxWidth()
                                .weight(1f),
                            contentAlignment = Alignment.Center,
                        ) {
                            CircularProgressIndicator(
                                modifier = Modifier.semantics {
                                    contentDescription = "Loading albums"
                                },
                            )
                        }
                    }
                    else -> {
                        LazyVerticalGrid(
                            state = gridState,
                            columns = GridCells.Adaptive(minSize = 156.dp),
                            contentPadding = PaddingValues(16.dp),
                            horizontalArrangement = Arrangement.spacedBy(16.dp),
                            verticalArrangement = Arrangement.spacedBy(20.dp),
                            modifier = Modifier
                                .fillMaxWidth()
                                .weight(1f),
                        ) {
                            items(
                                count = pagerState.items.size,
                                key = { index -> pagerState.items[index].id },
                            ) { index ->
                                AlbumCard(
                                    core,
                                    pagerState.items[index],
                                    isOnline = isOnline,
                                    onClick = { openAlbum(pagerState.items[index]) },
                                )
                            }
                            if (pagerState.loading && pagerState.items.isNotEmpty()) {
                                item(span = { GridItemSpan(maxLineSpan) }) {
                                    Box(
                                        modifier = Modifier
                                            .fillMaxWidth()
                                            .padding(8.dp),
                                        contentAlignment = Alignment.Center,
                                    ) {
                                        CircularProgressIndicator(
                                            modifier = Modifier.semantics {
                                                contentDescription = "Loading more albums"
                                            },
                                        )
                                    }
                                }
                            }
                            pagerState.error?.let { message ->
                                item(span = { GridItemSpan(maxLineSpan) }) {
                                    Text(
                                        text = message,
                                        color = MaterialTheme.colorScheme.error,
                                        style = MaterialTheme.typography.bodySmall,
                                        modifier = Modifier.padding(8.dp),
                                    )
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun SyncProgress(phase: SnapshotSyncPhase, completed: ULong, total: ULong) {
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 16.dp, vertical = 4.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        val label = when (phase) {
            SnapshotSyncPhase.CONNECTING -> "Connecting"
            SnapshotSyncPhase.ARTISTS -> "Syncing artists"
            SnapshotSyncPhase.ALBUMS -> "Syncing albums"
            SnapshotSyncPhase.TRACKS -> "Syncing tracks"
            SnapshotSyncPhase.COMPLETE -> "Finishing sync"
            else -> "Syncing"
        }
        val progress = if (total > 0UL) " · $completed/$total" else if (completed > 0UL) " · $completed" else ""
        Text(
            text = "$label$progress",
            style = MaterialTheme.typography.labelMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        LinearProgressIndicator(modifier = Modifier.fillMaxWidth())
    }
}

@Composable
private fun SyncFailure(message: String?, busy: Boolean, onRetry: () -> Unit) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 16.dp, vertical = 4.dp),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            text = message ?: "Library sync failed.",
            color = MaterialTheme.colorScheme.error,
            style = MaterialTheme.typography.bodySmall,
            modifier = Modifier.weight(1f),
        )
        TextButton(onClick = onRetry, enabled = !busy) {
            Text("Retry")
        }
    }
}

@Composable
private fun AlbumCard(
    core: CoreClient,
    album: AlbumCardDto,
    isOnline: Boolean,
    onClick: () -> Unit,
) {
    val density = LocalDensity.current
    val context = LocalContext.current
    val coverArtId = album.coverArtId
    Column(
        verticalArrangement = Arrangement.spacedBy(6.dp),
        modifier = Modifier
            .heightIn(min = 48.dp)
            .clickable(role = Role.Button, onClick = onClick),
    ) {
        BoxWithConstraints(
            modifier = Modifier
                .fillMaxWidth()
                .aspectRatio(1f)
                .clip(RoundedCornerShape(12.dp))
                .background(MaterialTheme.colorScheme.surfaceVariant),
        ) {
            if (coverArtId != null) {
                val sizePx = with(density) { maxWidth.roundToPx().coerceAtLeast(1) }
                val url by produceState<String?>(
                    initialValue = null,
                    coverArtId,
                    sizePx,
                    isOnline,
                ) {
                    value = withContext(Dispatchers.IO) {
                        runCatching {
                            if (isOnline) {
                                core.coverArtUrl(coverArtId, sizePx)
                            } else {
                                core.cachedCoverArtUrl(coverArtId, sizePx)
                            }
                        }.getOrNull()
                    }
                }
                val coverUrl = url
                if (coverUrl != null) {
                    val request = remember(coverUrl, coverArtId, sizePx) {
                        ImageRequest.Builder(context)
                            .data(coverUrl)
                            .size(sizePx, sizePx)
                            .precision(Precision.EXACT)
                            .allowHardware(true)
                            .memoryCacheKey("cover-art:$coverArtId:$sizePx")
                            .diskCacheKey("cover-art:$coverArtId:$sizePx")
                            .build()
                    }
                    AsyncImage(
                        model = request,
                        contentDescription = album.name,
                        contentScale = ContentScale.Crop,
                        modifier = Modifier.fillMaxSize(),
                    )
                }
            }
        }
        Text(
            text = album.name,
            style = MaterialTheme.typography.bodyMedium,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        Text(
            text = album.artist,
            style = MaterialTheme.typography.labelSmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

private fun formatBytes(bytes: ULong): String {
    val value = bytes.toDouble()
    return when {
        bytes >= 1024UL * 1024UL -> "%.1f MB".format(value / (1024.0 * 1024.0))
        bytes >= 1024UL -> "%.0f KB".format(value / 1024.0)
        else -> "$bytes B"
    }
}

private fun randomSalt(): String {
    val bytes = ByteArray(16)
    SecureRandom().nextBytes(bytes)
    return bytes.joinToString("") { "%02x".format(it) }
}


private class LoginLockedOutException(val remainingMs: Long) : Exception("login locked out")
