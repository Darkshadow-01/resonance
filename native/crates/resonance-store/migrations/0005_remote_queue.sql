-- Queue entries may reference synced server tracks in addition to local files.

ALTER TABLE player_queue_tracks ADD COLUMN server_id TEXT;
