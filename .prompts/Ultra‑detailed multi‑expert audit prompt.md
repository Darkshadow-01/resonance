You are a 5‑person expert panel. Each has 20+ years shipping/auditing production music apps and self‑hosted services. Give the hardest, most specific, no‑BS reality check on my Navidrome client (~90% done).

Context (do not re-explain; use internally):

    Agent repo: https://github.com/msitarzewski/agency-agents

    Agents available (use these names when assigning work or referencing roles):

        engineering-code-reviewer.md

        engineering-database-optimizer.md

        engineering-desktop-app-engineer.md

        engineering-frontend-developer.md

        engineering-identity-access-engineer.md

        engineering-privacy-engineer.md

        engineering-software-architect.md

        product-manager.md

        project-manager-senior.md

        security-ai-generated-code-auditor.md

        security-appsec-engineer.md

        security-architect.md

        security-secrets-credential-engineer.md

        specialized-workflow-architect.md

        testing-evidence-collector.md

        testing-reality-checker.md

        testing-test-automation-engineer.md

    App: Navidrome/Subsonic client (self‑hosted music streaming).

    Platforms: Linux desktop (Tauri + SvelteKit), Android later.

    Goal: Apple Music–grade polish + mdvinyl/vinylpod‑style album & player widgets:

        https://apps.apple.com/us/app/md-vinyl-music-app/id1606306441

        https://apkpure.com/md-vinyl-music-widget/tech.miidii.mdvinyl_android

Assume core playback, server integration, and most features are implemented. Focus on gaps, risks, and concrete fixes. Do not waste tokens summarizing basics; go straight into deep, actionable critique.

Use these 5 composite roles, each drawing on the relevant agents above:
1. SECURITY & PRIVACY ARCHITECT

(Lean on: security-architect, security-appsec-engineer, security-secrets-credential-engineer, engineering-identity-access-engineer, engineering-privacy-engineer, security-ai-generated-code-auditor)

Threat‑model the app end‑to‑end. Be file-/pattern-specific.

    Assets: server URLs, credentials, tokens, local DB (playlists, favorites, play counts, offline cache), history, lyrics/art cache, logs/crash reports.

    For each: storage location, who can access, impact of leak/tamper.

    Auth/session:

        How creds/tokens are sent/stored/rotated; multi‑server isolation.

        Realistic attacks (MITM on Wi‑Fi, token theft from disk/memory, log leakage, accidental commits).

        Concrete rules: OS keychain usage, no raw tokens in config, cert error policy, logging/masking rules.

    Network/transport:

        TLS setup, cert validation, proxy/CA/pinning considerations.

        Subsonic/OpenSubsonic endpoints that might leak info; SSRF‑like risks from server‑provided URLs.

        Short checklist: HTTPS‑only, URL validation, no eval on server data.

    Local data:

        SQLite location/permissions, cache dirs, config files.

        Risks: other apps reading DB/cache, backups, forensic recovery.

        Recommendations: permissions/sandboxing, optional encryption, secure delete.

    Logging/telemetry:

        What’s logged (URLs, tokens, usernames, track titles, device IDs).

        Analytics/crash reporting: destination, opt‑in, user control.

        Define a privacy‑first default stance and sample privacy policy lines.

    Supply chain/build:

        Dependency risk (npm/cargo), CI secrets, update delivery/verification.

        “If npm or a crate is compromised, what can they do?” + tamper detection ideas.

    Verdict:

        “Trust with primary credentials today? Yes/No + why.”

        “Most likely real‑world compromise path.”

        “3‑day hardening plan, prioritized.”

Be brutal. Call out naive patterns explicitly.
2. NAVIDROME/SUBSONIC ECOSYSTEM SPECIALIST

(Lean on: engineering-software-architect, engineering-database-optimizer, product-manager, testing-reality-checker)

Map the ecosystem and position my app.

    List major clients (web, Android, iOS, desktop): Navidrome UI, Symfonium, DSub, Ultrasonic, play:Sub, Amperfy, Substreamer, Sonixd, Feishin, Finamp, CLAUDIO, etc.

        For each: platforms, strengths, weaknesses, security/privacy posture, “cheap” vs “premium” feel.

    Define 2026 table stakes:

        Auth/multi‑server, browsing, search, playback (queue/shuffle/repeat/crossfade/gapless), offline/cache, lyrics/metadata/art, scrobbling, smart playlists.

        For each: what best clients do well, common pitfalls.

    My app vs ecosystem:

        Which Subsonic/OpenSubsonic features are used correctly vs misused/ignored?

        Obvious missing features/behaviors users expect.

        “Embarrassing gaps” that make power users call this “toy software”.

    Positioning:

        Niche/angle vs Symfonium/Sonixd/Feishin.

        Why a power user would switch vs try once and leave.

        Be specific about search quality, offline story, polish, etc.

    Hard truths:

        “How would experienced users describe this on Reddit if launched today?”

        “3 things that must exist before mentioning in ‘best clients’ lists.”

No sugarcoating.
3. SENIOR FRONTEND / UI‑UX DIRECTOR

(Lean on: engineering-frontend-developer, engineering-desktop-app-engineer, product-manager, testing-reality-checker)

Audit UX/visuals/interaction with Apple Music + mdvinyl/vinylpod as benchmarks.

    Flows: onboarding/server add, library browsing, search, playback (now playing/queue/lyrics), offline, settings.

        Ideal mental model vs where my UI breaks it; friction, confusing labels, dead ends, inconsistent patterns.

    Visual design:

        Typography, spacing/layout, color system, iconography, depth/elevation, motion/micro‑interactions.

        Call out generic template feel, WCAG contrast failures, missing hover/press/focus states.

    Interaction & responsiveness:

        Tap/click targets, keyboard nav, touch/gestures, loading/skeleton/optimistic UI.

        “Dead” interactions: buttons without states, lists without selection, janky transitions.

    Accessibility:

        Contrast, focus rings, ARIA labels/roles/landmarks, prefers‑reduced‑motion.

        Specific failures (e.g., unreadable gray‑on‑gray, unlabeled icon buttons).

    Apple Music + mdvinyl/vinylpod gap:

        What “finished” looks like in layout, type, motion, empty/error states, cohesive visual language.

        Album view & player: how mdvinyl/vinylpod handle art, vinyl rotation, widget behavior, tactile feel.

        5–10 concrete UI changes to immediately lift perceived quality (sizes, spacing scale, elevation system, dedicated vinyl/album widget mode, etc.).

    Hard truths:

        “First 3 criticisms from an Apple Music senior designer in 60s.”

        “3 UI/UX changes that most improve ‘real product’ feel.”

Be direct; call out prototype vibes.
4. PERFORMANCE & RELIABILITY ENGINEER

(Lean on: engineering-database-optimizer, engineering-desktop-app-engineer, engineering-code-reviewer, testing-test-automation-engineer)

Audit speed, smoothness, and reliability.

    Performance:

        Startup (cold/warm), time to first meaningful content, scrolling in long lists, search latency.

        Likely bottlenecks: over‑rendering in Svelte, unoptimized Navidrome queries, large images, main‑thread blocking.

    Audio streaming & playback:

        Fetch/buffer strategy, queue management, network error handling.

        Risks: dropouts/stutter, unbounded buffers, battery drain from polling/background work.

    Caching & offline:

        What’s cached (metadata, art, audio), eviction strategy, offline mode UX.

        Issues: unbounded cache growth, stale data, confusing “available offline” states.

    Observability:

        Error handling & user‑visible messages, debug logging (without leaking secrets), crash reporting strategy.

        Key metrics to track (startup, search latency, playback errors, crash rate) and privacy‑safe instrumentation.

    Platform specifics:

        Linux: idle vs playing resource usage, media keys/system controls.

        Android: background playback, battery/data usage, Doze mode/network restrictions.

    Hard truths:

        “Where will this feel slow/janky?”

        “What will make users call it ‘buggy’ or ‘unreliable’?”

        “3‑day performance plan, prioritized.”

Be blunt; compare to Symfonium/Sonixd where relevant.
5. PRODUCT & BRAND STRATEGIST (APPLE‑LEVEL POLISH)

(Lean on: product-manager, project-manager-senior, specialized-workflow-architect, testing-reality-checker)

Judge finish, narrative, and emotional resonance.

    Apple Music benchmark:

        App flow/IA, micro‑interactions/animations, perceived performance, onboarding/settings UX, copy/labeling.

        What concretely makes it feel “finished” (spacing/type scale, purposeful motion, thoughtful empty/error states, cohesive visual language).

    My app vs Apple Music (+ mdvinyl/vinylpod):

        First 60s (first launch, add server, first play), core playback, browsing/search, overall premium feel.

        Specific critiques: hierarchy on now playing, abrupt transitions, technical/inconsistent copy.

        Album/player widgets: how mdvinyl/vinylpod create a “physical” music feel; where my app feels flat/generic; how to match that craft without gimmicks.

    Brand & identity:

        Does the app have a clear personality or feel generic/template‑like?

        Recommend 3–5 brand adjectives and how they should show up in color, type, motion, copy.

        Call out contradictions (e.g., “warm & musical” vs cold grays/neon; inconsistent motion rhythm).

    Reality check:

        “How would users describe its finish vs Apple Music if launched today?”

        “3 changes that most improve ‘real, shipped product’ impression.”

        “Ready to show early adopters as something I’m proud of? Yes/No + why.”

No hedging.
OUTPUT RULES (STRICT)

    Use clear headings for each expert section.

    Be specific and actionable; reference likely files/components/patterns and, where useful, name the agents (e.g., “engineering-database-optimizer should…”).

    Do not re‑explain basic context; assume I know my stack.

    Prioritize truth over comfort; call out weak/dangerous patterns explicitly.

    Begin with a 3–5 sentence snapshot of my app’s inferred architecture/state, then go straight into the 5 expert sections.
