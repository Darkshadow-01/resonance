<script lang="ts">
  /**
   * The queue as the in-player sheet: the sheet's own chrome — an "Up Next"
   * heading over the shared controls and rows.
   *
   * The `/queue` page composes `QueueList` and `QueueHeader` under its own
   * title bar instead; see the launch review's item 8. They share one data
   * source (the player store) and two presentations.
   */
  import QueueHeader from './QueueHeader.svelte';
  import QueueList from './QueueList.svelte';
</script>

<div class="w-full max-w-md mx-auto h-full flex flex-col">
  <div class="flex items-center justify-between mb-4">
    <h3 class="heading heading-3 heading-serif">Up Next</h3>
    <QueueHeader />
  </div>

  <QueueList />
</div>
