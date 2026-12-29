package com.darkshadow.resonance.core

import androidx.compose.runtime.Immutable
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import uniffi.resonance.AlbumCardDto
import uniffi.resonance.AlbumPageCursor

@Immutable
data class AlbumPagerState(
    val items: List<AlbumCardDto> = emptyList(),
    val nextCursor: AlbumPageCursor? = null,
    val loading: Boolean = false,
    val initialLoading: Boolean = false,
    val endReached: Boolean = false,
    val error: String? = null,
)

/**
 * Keyset-paged album data layer feeding the Compose grid. Holds only loaded
 * pages in memory and advances using the cursor returned by the Rust core.
 */
class AlbumPager(
    private val core: CoreClient,
    private val serverId: String,
    private val pageSize: Int = DEFAULT_PAGE_SIZE,
) {
    private val mutex = Mutex()
    private val _state = MutableStateFlow(AlbumPagerState())
    val state: StateFlow<AlbumPagerState> = _state.asStateFlow()

    suspend fun refresh() {
        mutex.withLock {
            _state.value = AlbumPagerState(loading = true, initialLoading = true)
            fetchPageLocked(reset = true, cursor = null)
        }
    }

    suspend fun loadNextPage() {
        mutex.withLock {
            val current = _state.value
            if (current.loading || current.endReached) return@withLock
            if (current.nextCursor == null && current.items.isNotEmpty()) return@withLock
            fetchPageLocked(reset = current.items.isEmpty(), cursor = current.nextCursor)
        }
    }

    private suspend fun fetchPageLocked(reset: Boolean, cursor: AlbumPageCursor?) {
        val base = _state.value
        _state.value = base.copy(
            loading = true,
            initialLoading = reset && base.items.isEmpty(),
            error = null,
        )
        try {
            val page = withContext(Dispatchers.IO) {
                core.albumsPage(serverId, pageSize, cursor)
            }
            val existing = if (reset) emptyList() else _state.value.items
            val seen = existing.mapTo(HashSet()) { it.id }
            val merged = (existing + page.items.filter { seen.add(it.id) })
                .take(MAX_ITEMS)
            val bounded = merged.size >= MAX_ITEMS
            _state.value = _state.value.copy(
                items = merged,
                nextCursor = if (bounded) null else page.nextCursor,
                loading = false,
                initialLoading = false,
                endReached = bounded || page.nextCursor == null,
                error = if (bounded) "Showing the first $MAX_ITEMS albums; narrow your library to browse further." else null,
            )
        } catch (error: Throwable) {
            _state.value = _state.value.copy(
                loading = false,
                initialLoading = false,
                error = safeCoreErrorMessage(error, "Unable to load albums."),
            )
        }
    }

    companion object {
        const val DEFAULT_PAGE_SIZE = 12
        const val MAX_ITEMS = 500
    }
}
