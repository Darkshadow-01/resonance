-- Optional server-provided SHA-256 used to verify downloads before promoting.

ALTER TABLE tracks ADD COLUMN checksum_sha256 TEXT;
