# Rise of Empires multiplayer server

The server runs each match, assigns players to seats and schedules their orders.
The client sends orders and draws snapshots. Single-player runs the same
simulation locally. The server, client and test bot use this workspace's
`protocol`, `shared` and `sim` crates and the same lockfile.

## Run locally

From the repository root, run these in separate terminals.

```sh
BIND=127.0.0.1 cargo run --locked -p rise-server
cargo run --locked -p client
```

Development clients default to `ws://127.0.0.1:8080/ws`. For a headless check,
start a test match with a computer opponent and verify the snapshot hashes.

```sh
cargo run --locked -p rise-server --bin bot -- --name Ada --seconds 10 host --ai 1
curl -fsS http://127.0.0.1:8080/healthz
```

`/healthz` reports the workspace release as `game_version` and the multiplayer
wire version as `protocol_version`. The server and desktop builds inherit the
workspace version. Clients can connect across releases that share a protocol.
Desktop clients check the official server here before connecting. Keep health
responses public, small and uncached. All servers must still enforce the
WebSocket handshake, including reconnects. See [desktop update coordination](../docs/native-updates.md#multiplayer-decision).

Matches and lobbies live in memory. A server asked to stop (`SIGTERM` or
Ctrl-C) opens no new ones, lets running matches go on for `DRAIN_SECONDS`,
tells their players how long that is, and stops as soon as nobody plays.
PostgreSQL is optional. Without it, accounts, match history and persistent
usage reports are off. With it, the server creates its tables at startup.
Use a dedicated database and supply settings through the environment.
Never commit a database URL, service credential or player record.

## Configuration

| Setting | Purpose |
| --- | --- |
| `BIND`, `PORT` | Listen address and port. Defaults to `0.0.0.0` and `8080`. |
| `ALLOWED_ORIGINS` | Comma-separated browser origins. Set these explicitly on public hosts. Native clients can omit Origin. |
| `MAX_CONNECTIONS`, `MAX_CONNECTIONS_PER_ADDRESS` | Default limits of 1000 total and 64 per address. |
| `MAX_LOBBIES`, `MAX_LOBBIES_PER_ADDRESS`, `MAX_MATCHES` | Defaults of 200 lobbies, 16 of them opened from one address, and 50 simultaneous matches. |
| `DRAIN_SECONDS` | How long running matches may go on once the server is asked to stop. Defaults to none. On Railway it follows the service's draining time. |
| `RECONNECT_GRACE_SECS`, `TICK_RATE` | Defaults of 300 seconds to reconnect and 20 simulation ticks per second. |
| `DATABASE_URL` | PostgreSQL connection string for accounts, histories, usage reports and manual feedback. |
| `STATS_TOKEN`, `EVENTS_KEEP_DAYS` | Password for optional stats access and usage report retention in days. Stats access defaults to off. Retention defaults to 400 days. |
| `SIGNIN_FROM`, `SIGNIN_LINK` | Verified sender and the URL of your own sign-in page. Set your own link before enabling email on a fork. |
| `CLOUDFLARE_ACCOUNT_ID`, `CLOUDFLARE_API_TOKEN` | Sign-in mail provider. `RESEND_API_KEY` selects the fallback provider if Cloudflare is unconfigured. |
| `CLOUDFLARE_ONLY`, `EDGE_SECRET` | Optional origin restrictions for deployments behind a trusted proxy. |

See [config.rs](src/config.rs) for validation and provider URL overrides.
Tests use a local mail service stand-in.

## Live Ops

**Game Open Now** on `/stats/live` estimates how many installations currently report an open game. The authenticated `/stats/api/live` response includes `presence` with `total`, `web`, `native`, `modes` and `expires_after_secs`. Like the other live counters, this is a server-wide snapshot, independent of the historical filters. Multiple tabs count once. Separate installations can belong to the same person.

Deploy the server first. The previous server rejects a check-in with a `mode` field. Updated clients with Usage reports on post to `/presence` on startup, on mode changes and about every 30 seconds, even outside multiplayer. A close applies only to that session. Offline, suspended or terminated clients stop counting after 150 seconds without a check-in. Players who disable reports and clients older than the first presence release are absent. Check-ins use a separate rate limit and stay in process memory only when both stats and event storage are configured. Restarting clears the live count until clients check in again.

Each installation contributes to one mode. `menu` includes game setup and profile. `tutorial` includes preparation, `campaign` includes the map and battles, `single_player` includes quick, custom and loaded skirmishes, `multiplayer` includes the lobby and `replay` covers recorded games. Pausing preserves the mode. A reporting client without a mode appears under `unknown`. For several tabs the most recent game mode change wins over an idle menu. No focus information is collected.

Every five seconds the server counts open installations, even when the dashboard is closed. For each five-minute UTC interval, `presence_peaks` saves the browser and desktop counts at the moment their combined total first reached its peak. No IDs or modes go into this table. The `presence_history` array covers the last 288 intervals. The `daily_peaks` array covers 30 UTC days including today. Each point contains `at` (observation time in Unix seconds), `total`, `web` and `native`. A missing observation leaves a gap. Short sessions can fall between observations. These fixed windows are server-wide and independent of the existing multiplayer `samples`. The usual `EVENTS_KEEP_DAYS` retention applies.

## Gameplay analytics

Deploy the server before publishing clients that send the `campaign` event.
The existing events table holds these reports without a schema migration.
Older clients still contribute their original fields. The new breakdowns
start with the first updated clients and cannot be reconstructed from old saves.

**Matches** combines saved match history with tutorial attempts and real-time campaign battles from optional usage reports. Choose **Tutorial** or **Campaign battle** under **All kinds** (`kind=tutorial` or `kind=campaign` on `/stats/api/matches`). Each battle start or resume is one attempt. Map actions and automatic defenses stay in Gameplay. A skirmish with the Conquest victory rule is still a skirmish.

The list uses starts and reports received in the selected period. A missing end leaves the outcome unknown and the last reported play time is a lower bound. Resuming a rescued tutorial starts another attempt. Its earlier steps are excluded from that attempt’s progress counts. Older tutorial steps without a match number appear only when the session has one recorded tutorial attempt. Reported attempts have no profile, timeline or replay link. Searching by player, email or match UUID covers history only. Platform and country filters and the skirmish and loaded modes require a matching usage report for a history row.

**Gameplay & Balance → Match exits & building placement** uses starts in the selected period, once per reporting player in a match. Reports are joined by installation, run and match number, even in multiplayer. Only evidence received within the period counts. A decision or resignation takes precedence over an exit action, then a linked panic or fatal page or graphics error. A plain `left` has unknown cause. A missing end can include active matches. Errors without a match number stay in Performance. Choosing Skip tutorial leaves the match running, so the skip count overlaps the outcomes.

**Performance → Client errors & crashes** includes page warnings and failures during page teardown. Both stay out of the error alert count. A panic can include a code such as `winit-web:683:69`, which points to line 683, column 69 of Winit’s web event loop runner. Other file codes use 32-bit FNV-1a over the UTF-8 path after the last `src/` (or the basename). To find candidates, check out the reported version and run this from the repository root, replacing the example code. Multiple crates can have the same relative path.

```sh
git ls-files -z '*.rs' | node -e '
const paths = require("fs").readFileSync(0, "utf8").split("\0").filter(Boolean);
for (const path of paths) {
  const key = path.includes("src/") ? path.split("src/").pop() : path.split("/").pop();
  let id = 0x811c9dc5;
  for (const byte of Buffer.from(key)) id = Math.imul(id ^ byte, 0x01000193);
  if ((id >>> 0).toString(16).padStart(8, "0") === process.argv[1]) console.log(path);
}' 2882d7e1
```

Progress and end reports carry cumulative counts. Each building group and reason uses the highest count seen, up to 255 per player start. One reporting player can encounter multiple rejections. An issued order can still fail in the simulation. Samples can be missing, and the first rejection can trigger one, so coverage can favor matches with a rejection. Compare counts among sampled starts with that limitation in mind.

These fields extend existing JSON event kinds. Older servers accept the reports but discard the new fields. Update the server first to retain them. There is no database migration or multiplayer version change.

Under **Gameplay & Balance → Gameplay activity** in `/stats`, three views show different populations.

- **Features** counts each non-tutorial match once among matches with a feature sample. Clients check their own units and technology once per game second and at the result. Progress and end reports carry the accumulated flags. A saved state can already contain a feature and a brief action can escape sampling. Multiplayer combines all reporting players in the filter. A nuclear draw is a match-wide observation.
- **Match rules** covers fresh skirmishes and multiplayer games with reported settings. Classic wins use the winner's reported condition, including outcomes seen by a losing player.
- **Conquest** shows campaign discovery above the existing action totals. The totals include older builds and count actions on the strategic map, distinct installations per action and median turn. A player can load the same save repeatedly. The `campaign` mode filter includes battles, while the `conquest` victory rule remains a separate match option.

#### Campaign discovery

In `/stats/api/gameplay`, `campaign_discovery.reporting` counts distinct installations with a launch or campaign report received in the selected period. Selecting campaign mode limits this base to campaign reports. Other modes exclude campaign discovery. Platform, version, country and developer exclusions apply as usual. The denominator for each share is `supported`, the subset with a report marked `campaign_discovery: true`. Each row counts distinct installations with that milestone on a marked report. An upgrade never reclassifies older events.

Setup counts once per visible visit, before any turn. Starts combine historical and shuffled games. A successful restore counts separately, even on turn one. The first accepted strategic order after a new start and the first after a restore have separate counters. These include moving, spending tribute, playing a card, ending a turn, choosing automatic defense and committing an attack. Reopening a pending battle and resolving it do not repeat the order. The existing `attack` count still measures resolved real-time attacks.

These counts overlap. Reports can arrive independently or outside the period, and one install may play several campaigns. The numbers cannot establish an ordered funnel or completion rate. No campaign identifier is collected.

Update the server first. Older servers ignore the optional support flag and reject the new campaign actions (`setup`, `first_order`, `first_order_after_resume`). Old clients keep sending their existing reports. This change needs no schema migration or multiplayer version bump.

## Manual game feedback

Players can choose **Feedback** in the main menu or pause menu, including when usage reports are off. The single-player console still supports `feedback Show a rally marker near the Town Center` and `retry-feedback`. Both paths post to `/feedback` without an account key. The only successful response is a receipt containing the random report ID. Retrying reuses the original payload and ID. Reusing an ID with different text, context or image returns a conflict.

**Stats & Admin → Feedback** lists private reports newest first. Open **Match details** for the game sample or **View screenshot** to fetch a picture on demand. The list at `/stats/api/feedback?limit=25&offset=0` (maximum 50) and `/stats/api/feedback/{id}/screenshot` use the same operator authentication as other stats reads and return `Cache-Control: no-store`. Configure `STATS_TOKEN` and `DATABASE_URL` for the inbox. No report content is included in usage stats, CSV, account downloads or match history.

**Rollout**

1. Upgrade the server and bundled admin UI together before publishing clients. At startup the database role must be able to create or alter `player_feedback` and its index. Existing rows gain a nullable `screenshot BYTEA` column. The role revokes table access from `PUBLIC`. No backfill or multiplayer protocol bump is needed.
2. Check the browser game's origin in `ALLOWED_ORIGINS` and allow POST bodies of up to 715,436 bytes on `/feedback`. Keep raw request and response bodies out of proxy logs. The server retains the 16 KiB metadata and 2,000 UTF-8 byte message limits, plus up to one base64-encoded 512 KiB RGB PNG (960 × 540 maximum). The existing per-network and global quotas apply. Multiplayer and replay reports are text-only.
3. On a test server, submit from the main menu, confirm the receipt in the inbox, then retry a local match report and check there is only one row. Confirm unauthenticated reads fail and the screenshot opens only on request. Older clients and text-only local match reports use the original JSON. An older server will reject menu reports and images. The client reports failure and never silently removes an attachment. A rollback can leave the additional column in place.

The database stores the receipt ID, timestamp, message, context and optional image separately from account and usage tables. No account key, installation ID or network address is stored with a report. Operators can also look up a receipt directly in the private database.

```sql
-- Most recent reports with enough context to triage.
SELECT id, received_at, message, context->>'version' AS version,
       context->>'map' AS map, context->>'tick' AS tick
FROM player_feedback
ORDER BY received_at DESC
LIMIT 25;

-- Full state sample for a receipt from the console or the query above.
SELECT message, jsonb_pretty(context)
FROM player_feedback
WHERE id = 'ad8f1ee4793b414abaea546ba3095390';
```

Feedback, including any attached image, stays until an operator deletes its row from `player_feedback` by receipt ID. It is outside automatic usage report retention and account deletion. Monitor storage and remove reports that are no longer needed.

## Verify

```sh
cargo test --locked -p rise-server
# Set TEST_DATABASE_URL to a disposable PostgreSQL database for the full suite.
cargo test --locked -p rise-server -- --include-ignored
cargo build --locked --profile server-release -p rise-server --bin rise-server
```

Database tests create and remove their own schemas. The [end-to-end
tests](tests/e2e.rs) use real WebSocket connections and check replay hashes.
Change wire formats in [protocol](../protocol/) and update the protocol
version in the same change as the corresponding client and server work.

## Container

Use the repository root as the build context. The server Dockerfile includes
the workspace manifests, simulation data and server dependencies. The runtime
image runs as an unprivileged user and includes the software notices in
`/usr/share/doc/rise-server/`.

```sh
docker build -f server/Dockerfile -t rise-server .
docker run --rm -p 127.0.0.1:8080:8080 rise-server
```

Deploy the server separately from the website. Point the build at
`server/Dockerfile`, use `/healthz` for readiness and preserve the service's
runtime settings. Include changes to the workspace manifests, `server/`,
`protocol/`, `shared/`, `sim/`, `assets/data/` and software notices when
filtering releases. A protocol bump requires coordinated client and server
releases.

Replacing a server ends its matches unless the host leaves it time between
`SIGTERM` and `SIGKILL`. Railway leaves none by default. Set the service's
draining time (`RAILWAY_DEPLOYMENT_DRAINING_SECONDS`) and the server lets
matches go on for all of it but the last ten seconds, while the new server
takes new players. A player who loses the connection in that time comes back
to the new server and has lost the match.

## License

[PolyForm Noncommercial 1.0.0](../LICENSE). See the [licensing guide](../LICENSING.md)
for community hosting, commercial use and earlier versions.
