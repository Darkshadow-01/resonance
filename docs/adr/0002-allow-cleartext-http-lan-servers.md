# 0002-allow-cleartext-http-lan-servers

Android builds permit cleartext HTTP traffic (`network_security_config.xml` sets `cleartextTrafficPermitted="true"`), even though the release manifest otherwise sets `usesCleartextTraffic=false`.

Self-hosted Navidrome/Subsonic servers commonly run plain HTTP on a LAN (homelab, Raspberry Pi, docker without TLS). Blocking cleartext in release builds would break those users — the primary audience per the PRD. Alternatives considered: debug-only cleartext (rejected: release builds could not reach `http://` LAN servers) and requiring TLS everywhere (rejected: server-side concern, not something the client can fix).
