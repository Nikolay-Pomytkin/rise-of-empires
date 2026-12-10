# Accounts, match history and sign-in: the plan

Nothing here is built yet. This is the plan, written on 9 December 2026 from the owner's answers to twenty questions, against game 0.6.0 (protocol 29) and the server at `f08332d`. It covers both repositories: this one and `rise-of-empires-server`.

## What players get

- **An account without asking for one.** Every copy of the game has a guest account from its first run. Nothing to fill in.
- **A match history**, on their Profile page. Every multiplayer match and every single-player match they played: when, which map, how long, who was in it, who won. Each entry opens to a results table, graphs of how the match went, and, for a multiplayer match, a replay to watch.
- **Sign-in by email, if they want it.** An emailed code (and a link) ties the account to an address, so the same history follows them to another computer or browser. No passwords.
- **A Resign button**, so there is a clean way out of a match.
- **Control.** A switch for single-player history, a way to delete the account from inside the game, and a privacy policy that says what is kept.

All of it ships in one release.

## Decisions

These are the owner's answers. The plan follows them.

| Question | Decision |
|---|---|
| Who has an account | Everyone: a guest account per copy of the game, made silently. Signing in only carries it to other devices. |
| Ways to sign in | Email only. No passwords, no Discord, no Google. |
| What the email carries | Both a code to type and a link. |
| Email service | Cloudflare Email Service, since December 2026. (Resend at first; the server still sends through it where only its key is set.) |
| How addresses are kept | As they are (not hashed, not encrypted). |
| Names | Free text as today: not unique, changed whenever. History shows the name used in each match. |
| Which matches | Multiplayer (recorded by the server) and single-player (reported by the game, marked as such). |
| Ratings | Not now. Results are recorded strictly enough to add them later. |
| Leaving a match | Recorded as Left. A new Resign order defeats the player properly. |
| Also kept per match | End-of-match figures, a timeline for graphs, and replays of multiplayer matches. |
| Single-player reporting | Its own switch, "Match history", on by default. |
| Who sees a history | Only the player, in the game. Nothing on the website, nothing public. |
| Guest history at sign-in | Merged into the email's account. |
| How long things are kept | History and figures for good. Replays and timelines 90 days. A guest account unused for a year is removed. |
| Policy text | Claude drafts a privacy policy and short terms; the owner reviews them before sign-in goes live. |
| Release | One release with everything. |
| Replay view | The whole map, with a switch to see it as any one player did. |
| Graphs | Population, army size, land held, income. |
| A deleted player in others' history | Shown as "Former player". |
| Top of the match history | A short summary: matches, wins, time played, most-played empire, for multiplayer and single-player separately. |

## How it works

### The account and the device key

Each copy of the game makes a random 256-bit **device key** on its first run and keeps it: in `account.ron` beside `settings.ron` on desktop, under `rise-rts.account` in `localStorage` in the browser. It is a secret, unlike the usage reports' install ID, and it lives apart from the settings so that the Defaults button and a shared settings file never touch it.

The server keeps only the SHA-256 of a key, in a `devices` table that says which account each key belongs to. A guest account has one device. Signing in points the device at the email's account; nothing on the device changes. Signing out makes the copy throw its key away and start a fresh, empty guest.

An account appears on the server the first time there is something to keep: a recorded match or a sign-in. A copy that never finishes a match leaves no row.

The key goes to the official server only (`net::DEFAULT_SERVER_URL`), over TLS, in a header or a message body and never in a URL. A server address a player typed in (`Settings::server_url`) is never sent the key, so matches played there are not recorded to the account.

### Signing in by email

1. Under Account on the game's Profile page (or in the account panel the Multiplayer screen opens) the player types an address. The game sends it to the server with its device key.
2. The server makes a 6-digit code, good for ten minutes and five tries, keeps its hash, and sends the email through the email service. It answers the same whether or not the address has an account: signing in and signing up are one thing.
3. The email has the code and a link to `https://rise-of-empires.com/signin/` with the code after the `#`, which browsers never send to a server.
4. **The code** is typed into the game. This is the way for the downloaded game.
5. **The link** opens a small page on the website. If that browser is the one that asked (the browser game and the page share `localStorage`: the game leaves a note of the address there with its key), the page finishes the sign-in and says to go back to the game, which notices. The game keeps the note for as long as the code works, whatever the player does meanwhile: with the Profile page left, the panel shut or the code gone back from, the link still signs in. While a code is waited for, Esc doesn't go back from it, and in the browser's full screen it leaves full screen, since that is what a player on the way to their email presses it for. Anywhere else the page only shows the code, large, to type in. A link never signs in a device other than the one it is opened on: that is the form of emailed link that cannot be used to trick someone into approving a stranger's sign-in.
6. On success: if the address is new, the guest account becomes that address's account. If the address already has an account, the guest's matches move into it and the guest account is removed.

Limits on asking for a code: one a minute and five an hour for a device, five an hour for an address, ten an hour for a sender's address, and 90 a day in all: some 2,800 a month, under the 3,000 a month Cloudflare's paid plan includes (below). Past the daily cap the game says sign-in is busy and to try tomorrow, and the stats page shows it.

Also under Account: Sign out, Sign out everywhere, Change address (a code to the new address and one to the current one, so a key alone never moves an account), Download my data, Delete account.

### What the server records of a multiplayer match

Today the match thread (`match_runner::run`) runs until everyone has gone and never looks at who won; a leaver's empire stays on the map, idle, and nothing notes it. The recorder changes that without changing how a match plays:

- **At the start** it writes the match and its players (humans with the name they used, their account if their copy sent a key, their empire, leader and colour; computers with theirs).
- **While it runs** it keeps every order as the server stamped it, a state hash every ten seconds, and a sample of each player's figures every thirty.
- **When a player is defeated, resigns or gives up their seat** it notes who and when.
- **When someone has won** (`PlayerStatus::Won`) the match is decided: the record is completed and written. A match that stops undecided is written when its thread ends.

Each human's outcome is one of four:

| Outcome | Meaning |
|---|---|
| Won | The sim named them the winner. |
| Defeated | Conquered, or resigned (the record says which). |
| Left | Gave up their seat (left, or did not reconnect within five minutes) before the match was decided and before being defeated. |
| Unfinished | Still playing when the match stopped under them: a server restart or failure. |

A match row written at the start and never completed (the server was killed) is marked Unfinished when the server next starts. Since only one server runs, any such row is an orphan.

The match gets an id the server makes, sent to clients in `MatchStarted`, so the game can open the entry when the match ends.

Writing never holds a match up. Match threads hand records to one writer task over a channel, as usage reports are kept today; while the database is away the writer holds them in memory up to a limit and then drops the oldest with a warning. "The database never stops the server" stays true.

Chat is never recorded.

### Single-player matches

The game reports a single-player match itself (`client/src/history.rs`, presentation only, nothing of it reaches the sim): when it is won or lost, and when it is left. Never the tutorial, never while "Match history" is off, never a match that stopped undecided in its first two minutes.

- A match has an id the game makes when it starts and keeps in its saves (`SavedView`), so a saved match carried on later updates its own entry instead of making a second. A decided result replaces an undecided one, and the newest decided result stands.
- An undecided single-player match shows as Unfinished, since it can still be carried on from a save.
- A match in which the developer console changed something is marked, and left out of the totals.
- A report that cannot be sent is kept (up to twenty) and tried again at the next start.
- The server takes it for what it is: the player's own word. It checks its size, shape and rate, shows it only to that player, and keeps single-player totals apart from multiplayer ones.

Figures and the timeline are reckoned by the same functions the server uses (in `shared`), from the same snapshots. Single-player replays are not kept.

### Resign

A new order, `GameCommand::Resign`, in single-player and multiplayer, from the pause menu, asked about first.

- The sim defeats the player: `PlayerStatus::Defeated`, as if conquered, so the victory rules need no change and the last player standing wins.
- There is no conqueror, so nobody inherits the empire: its units and buildings are removed and its land is free again. The one exception is a finished wonder, which the game never loses: it passes to the rival whose town center is nearest.
- The resigned player goes on watching, as a conquered one does today.
- Computer opponents never resign.

### The Profile page

A button in the top right corner of the main menu (the address signed in, or "Profile") opens the player's profile, a page of its own: the account on the left (who the player is, signing in, and everything else done with an account, each step in place) and the match history on the right. A window too narrow for both shows one at a time, by a tab, and there a guest is asked to sign in over the list. The main menu has no History button: the first build had one, and the account in a panel over the screen; only the Multiplayer screen, which a player in a lobby can't leave for another page, still opens the account as a panel.

The match history:

- **Top:** the summary, multiplayer and single-player side by side: matches, wins, time played, most-played empire.
- **List:** newest first, with a filter (all, multiplayer, single-player). A row has the date, map, how the match was won, its length, the outcome, the player's empire and leader, and who else was in it.
- **An entry opened:** the results table (each player's name, empire, leader, outcome, age reached, population, land, wonders, goals reached, loot), the graphs while they are kept, and Watch replay where there is one.
- The end-of-match screen gets a Results button that opens the entry, on the Profile page.
- When the server cannot be reached the page says so; nothing else in the game waits on it.

### Graphs

Four charts, one line per player in the colour they had in the match, with a legend, values under the pointer, and each player's age advances marked along the bottom: population, army size (units that fight, ships included), land held, and income (everything brought in a minute, all resources together).

One sim change is needed: `PlayerSnapshot::land_share` is filled in only in a territory match today, and the recorder needs it in every match. That changes snapshots, so the replay fixtures' hashes are regenerated.

### Replays

A replay is the match's seed and settings, every human order with its tick, and the state hashes. Computer opponents' moves are not stored: they act through commands the sim makes itself, so they come out the same again.

Watching one runs a sim on the player's machine (`SimRuntime::start_match` with the recorded seed and setup), feeds it the orders, and takes none from the viewer. Controls in the bottom bar, where the command card would be, give pause, speeds from half to eight times, restart, and jump ahead (by simulating fast; jumping back restarts first). The view opens with the whole map revealed, and a switch shows the match as any one player saw it, with their fog (from `SimRuntime::has_seen`) and their resource bar. Only the players who were in a match can fetch its replay.

**The limit to know about.** A replay is the orders, not a film: it plays right only under the same rules. An update that changes the rules, the data, the map generation or the wire encoding ends the replays recorded before it. The viewer checks the world it generates and then each recorded hash, and stops with a plain notice at the first difference instead of showing a match that never happened. The entry, its figures and its graphs stay. Since the browser game is always the newest build and releases are frequent, many replays will stop playing well before their 90 days. Keeping old replays playable (old sims, or full snapshots) is out of this plan.

It also means the server and the game must be built from the same sim: after a game release that changes the sim, replays recorded until the server is rebuilt will not play.

### Keeping and deleting

- History entries and figures: kept for good.
- Replays and timelines: 90 days.
- Sign-in codes: a day from being asked for (each works for ten minutes). Until then they count toward the limits, even once their account is deleted.
- A guest account not used for a year: removed with its history.
- **Delete account**, in the game: at once for a guest; a signed-in player confirms with a fresh emailed code. The account, its devices and its address go. Its rows in other players' matches stay with the name blanked ("Former player") and no link to anyone. Matches left with no account at all (every single-player match, for one) go entirely, replays and timelines with them.
- **Download my data** gives everything the server holds about the account, as JSON.

The server's cleaning task (`events::tend`, every six hours) does the removing.

### Usage reports stay apart

The usage reports name nobody, and accounts must not change that. The `events` table never gets an account, a device key or a match id; the account tables never get an install ID. A report already carries neither the seed nor any match id (checked: only a per-run match number).

One honest caveat for the policy: both live in one database, and someone with that database could pair many reports with matches by their times and settings. The policy should say the two are kept apart and not joined, which is true, and not that they cannot be.

### The policy pages

Three new pages on the website, copied by `scripts/build-site.sh` like the rest of `site/`: `/privacy/`, `/terms/` and `/signin/` (the link's page). The footer links the first two, and the sign-in panel links both.

The privacy policy is written from what the server keeps:

- a random key per copy of the game (as a hash), and when it was last used;
- for a signed-in account, the email address;
- for each match: when, its settings, and each player's name as typed, empire, leader, outcome and figures; for 90 days its timeline and, for multiplayer, its orders;
- no passwords, no chat, no network addresses;
- who else handles it: Railway (the server and database), Cloudflare (the website, the proxy in front of the server, and the sign-in email, of which it keeps its own log);
- how to see it, delete it, and switch single-player history off;
- that usage reports are separate and carry no account.

It needs from the owner: who is named as responsible, a contact address, a minimum age, and a read by someone who knows the law where they live. Claude's draft is a draft, not legal advice.

The game shows no notice about any of this when it starts (the owner's decision; the first build of this had one, since taken out). A player learns of it from the Profile page, the "Match history" switch, the links under Account and the policy itself. Whether that is enough where players live is a question for the policy's review.

## The server's side

### Tables

In the same Postgres database as `events`, made by the same idempotent `SCHEMA` statements.

```sql
accounts (
  id UUID PRIMARY KEY,                 -- made by the server
  created_at TIMESTAMPTZ, last_seen_at TIMESTAMPTZ,
  email TEXT UNIQUE,                   -- lower case; NULL for a guest
  email_verified_at TIMESTAMPTZ
)
devices (
  key_hash BYTEA PRIMARY KEY,          -- SHA-256 of the device key
  account_id UUID REFERENCES accounts ON DELETE CASCADE,
  created_at TIMESTAMPTZ, last_seen_at TIMESTAMPTZ, platform TEXT
)
signin_codes (
  id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  key_hash BYTEA, email TEXT, purpose TEXT,   -- signin | change | delete
  code_hash BYTEA, created_at TIMESTAMPTZ, expires_at TIMESTAMPTZ,
  attempts SMALLINT, used_at TIMESTAMPTZ
)
matches (
  id UUID PRIMARY KEY,                 -- the server's for multiplayer, the game's for single-player
  kind TEXT,                           -- multiplayer | single
  started_at TIMESTAMPTZ, ended_at TIMESTAMPTZ,
  game_version TEXT, protocol_version INT,
  map TEXT, victory TEXT, difficulty TEXT, requirements BOOL, goals BOOL,
  humans SMALLINT, computers SMALLINT,
  seconds INT,                         -- on the match's own clock
  ending TEXT,                         -- running | decided | abandoned | server_shutdown | server_error
  console_used BOOL
)
match_players (
  match_id UUID REFERENCES matches ON DELETE CASCADE,
  player SMALLINT,                     -- the sim's player id
  account_id UUID REFERENCES accounts ON DELETE SET NULL,
  human BOOL, name TEXT, empire TEXT, leader TEXT, colour SMALLINT,
  outcome TEXT,                        -- won | defeated | left | unfinished
  resigned BOOL, left_at_seconds INT, defeated_at_seconds INT,
  age SMALLINT, population INT, land INT, wonders SMALLINT, goals SMALLINT, loot INT,
  PRIMARY KEY (match_id, player)
)
match_timelines (match_id UUID PRIMARY KEY REFERENCES matches ON DELETE CASCADE,
                 data JSONB, expires_at TIMESTAMPTZ)
match_replays   (match_id UUID PRIMARY KEY REFERENCES matches ON DELETE CASCADE,
                 data BYTEA, bytes INT, expires_at TIMESTAMPTZ)
```

With an index on `match_players (account_id, match_id)`. The outcome, the resignation, the times and the head counts are what ratings would need later; a `ratings` table can be added beside these without touching them.

### Endpoints

All JSON, all with the device key as `Authorization: Bearer`, all behind the allowed origins with proper preflight answers (the browser game calls them across origins, which `/lobbies` does not need today).

| Call | Does |
|---|---|
| `GET /account` | Guest or signed in, the address, since when. |
| `POST /account/signin/start`, `/finish` | Ask for a code; hand one in. |
| `POST /account/email/start`, `/finish` | Change the address. |
| `POST /account/signout` | This device, or everywhere. |
| `POST /account/delete/start`, `DELETE /account` | Delete, with a code when signed in. |
| `GET /account/export` | Everything held about the account. |
| `GET /history` | The summary and a page of entries. |
| `GET /history/{match}` | One entry: players, figures, timeline if kept, whether a replay is. |
| `GET /history/{match}/replay` | The replay, for an account that was in the match. |
| `POST /history/single` | A single-player match, from the game. |

### Other changes

- `hub.rs`: a session and its seat carry the hash of the key the client's hello gave. A seat given up tells the match so (`MatchInput::Left`, apart from a dropped connection's `Detach`).
- `match_runner.rs`: the recorder described above, handed a channel in `MatchParams`.
- A new store module beside `events.rs` for accounts and history, with the writer task; `tend` gains the removals and the sweep of orphaned matches at start.
- A sender for the email service: one HTTPS call an email, the key or token as a bearer, and never a second try. Cloudflare Email Service's API (`POST https://api.cloudflare.com/client/v4/accounts/<account id>/email/sending/send`, the sender's name and address apart) where the account's id and a token are both set; Resend's, the first (`POST https://api.resend.com/emails`, with an `Idempotency-Key`), where only its key is. Never one after the other.
- Shutdown waits a few seconds for the writer to finish, so a redeploy records its interrupted matches.
- `/healthz` says whether accounts are kept and whether email is on. `/stats` gains counts only: accounts, signed-in accounts, matches recorded a day by kind, replays held and their size, sign-in emails sent today. Never a name or an address.
- New dependencies: a SHA-256, an HTTPS client, UUIDs for sqlx.
- Logs never carry a device key, a code or an address.

### Settings (Railway variables)

| Variable | For |
|---|---|
| `DATABASE_URL` | Already set. Without it, accounts and history are off and the server runs as before. |
| `CLOUDFLARE_ACCOUNT_ID` | The Cloudflare account the sign-in emails are sent through. |
| `CLOUDFLARE_API_TOKEN` | A token of that account with the Email Sending Write permission. Cloudflare sends only with both; with no sender set sign-in is off, and guests and history still work. |
| `SIGNIN_FROM` | The sender, for example `Rise of Empires <signin@rise-of-empires.com>`. Its domain must be the very one onboarded to Email Sending at Cloudflare: a subdomain is a domain of its own there, and an address at one that isn't set up is refused (a 403, with the reason in the server's log). |
| `RESEND_API_KEY` | Resend's key, from before the move. While it is set, taking one of Cloudflare's two away gives the sending back to Resend; removed once Cloudflare has carried real sign-ins. |
| `SIGNIN_LINK` | The link's page; defaults to `https://rise-of-empires.com/signin/`. |

## The game's side

| Where | What |
|---|---|
| `shared` | `GameCommand::Resign` (appended). The figures and timeline reckoned from a snapshot, one function each, used by the server and the client. |
| `sim` | Resign in `command_processor.rs`, with the rule above and tests. `land_share` in every match. Replay fixtures regenerated. |
| `protocol` | Version 30: the hello carries the device key (`Option`), `MatchStarted` carries the match id, and `GameCommand` has grown. `history.rs`: the JSON the game and server exchange, apart from the wire protocol as `telemetry.rs` is. `replay.rs`: the stored replay, so both ends read one format. |
| `client/src/account.rs` | The device key, where it is kept, what the server says of the account. |
| `client/src/http.rs` | Requests with answers, on both platforms: `ureq` on a thread on desktop (as `update.rs` does), the browser's `fetch` in WASM. |
| `client/src/history.rs` | Watching a single-player match and reporting it; the unsent reports. |
| `client/src/replay.rs` | Driving a session from a replay; `SimSession` gets a third way to run beside its own sim and a server's. |
| `client/src/ui/` | The Profile page (the account and sign-in, the match history), the account panel over the Multiplayer screen, an entry's table and graphs, the replay bar, Resign on the pause menu, Results on the end-of-match screen, the "Match history" switch. |
| `client/src/net.rs` | The hello's key, for the official server only. |
| `site/` | `/signin/`, `/privacy/`, `/terms/`, the footer. |
| Docs | README and AGENTS.md in both repositories, the wiki's victory page (Resign), the landing page's footer text. |

Usage reports gain no new kind: a resignation is a match lost.

## Build order

One release, but built and checked in this order, each step standing on the last. The game's work stays on one branch until the end, since every push to `main` deploys the browser game.

1. **Measure first.** Record a long match between bots on a local server and see how big its orders are once deflated, and how fast a sim replays. The replay size cap and the jump-ahead control depend on both. *Measured (December 2026):* a 45-minute match of seven hard computer opponents, their 4,677 orders counted as if people had given them, came to 14.8 orders a player-minute, 80,126 bytes encoded and 31,751 deflated: about 6 KB a player-hour, so eight people playing for four hours would make some 200 KB. A native release build replayed its 54,000 ticks in 23.7 seconds, 2,281 ticks a second, 114 times as fast as it was played. Hence a cap of 4 MB a replay (`protocol::replay::MAX_REPLAY_BYTES`), which no real match comes near, and a jump ahead that runs the sim for 24 ms of each frame (`JUMP_SLICE_MS`) and shows where it has got to, since a browser runs the sim slower than that.
2. **Sim and protocol.** Resign, `land_share`, protocol 30, the shared figures and timeline, the replay and history types. `cargo test --workspace`, fixtures regenerated.
3. **Server: accounts and recording.** Tables, device keys in the hub, the recorder and writer, the history endpoints. End-to-end tests against Postgres as today, including a match recorded by bots and replayed through a sim with every hash compared.
4. **Server: sign-in.** Codes, Resend (tests use a stand-in for it), merging, sign-out, deletion, export, the removals.
5. **Game: account and history.** The key, the hello, the match history (a History screen then, the Profile page now) and entries, single-player reporting, the switch, Resign.
6. **Game: graphs and replays.**
7. **Website and words.** The three pages, the policy drafts, README, AGENTS.md, wiki.
8. **The whole thing together**, natively and in a browser against a local server and database: a guest plays a multiplayer match and finds it in History; signs in; a second copy signs in with the same address and the histories merge; a replay plays to its end with every hash matching; an account is deleted and its opponent sees "Former player"; the database is stopped mid-match and the match goes on. The browser build stays under 25 MiB.

## Releasing it

1. The owner sets up the email service, the DNS records and the Railway variables (below). Nothing uses them until the server is deployed.
2. The owner has read the policy pages.
3. The game's pull request merges; CI deploys the website. From this moment the browser game speaks protocol 30 and the live server still speaks 29, so browser multiplayer is refused until step 4. History calls fail quietly meanwhile.
4. The server: `cargo update -p sim -p shared -p protocol`, tests, and a push to `main` once `/healthz` shows no matches being played. Railway redeploys.
5. A desktop release (0.7.0), since downloaded copies on protocol 29 are told to update.
6. A check on the live game: `/healthz` shows accounts kept and email on; a match played shows up in History; a sign-in with a real address works; `/stats` shows the counts.

## What the owner needs to do

- **Cloudflare Email Service** (the move, December 2026). Onboard the sending domain to Email Sending (done; Cloudflare adds an MX and an SPF record on `cf-bounce.<domain>`, a DKIM record on `cf-bounce._domainkey.<domain>` and, where there is none, a DMARC record). Sending to anyone but the account's own verified addresses takes the Workers Paid plan. Make an API token for the account with the Email Sending Write permission, and set it in Railway as `CLOUDFLARE_API_TOKEN` beside `CLOUDFLARE_ACCOUNT_ID`, with `SIGNIN_FROM` at the onboarded domain. Switch the domain's Email preview setting off, so Cloudflare does not keep the emails themselves. `/healthz` then says `"email_by":"cloudflare"`. Once real sign-ins have gone through, remove `RESEND_API_KEY`, and Resend's DNS records and account with it.
- **Resend** (how it began). An account, a sending domain and its DNS records at Cloudflare (an MX and an SPF record on `send.<domain>` and a DKIM record on `resend._domainkey.<domain>`), an API key in Railway as `RESEND_API_KEY`, and `SIGNIN_FROM` at that same domain: the root, `rise-of-empires.com`.
- **A contact address** for the policy, one that reaches a mailbox that is read.
- **The policy's particulars:** who is named as responsible, the minimum age, and a review.
- **Railway.** Database backups matter more once it holds addresses and history. And check how long Railway lets a service run after asking it to stop on a redeploy (unverified here): the recorder wants a few seconds.
- **Approve the server push** at release, as always.

Facts as read on 9 December 2026: Railway allows outbound SMTP only on its Pro plan and above and recommends an email service's HTTPS API on every plan, naming Resend. Resend's free plan sends 3,000 emails a month and 100 a day from up to 3 domains and keeps its logs 30 days; the next plan is $20 a month for 50,000. Resend offers a data processing addendum and says its primary processing is in the United States.

Facts as read on 10 December 2026, from Cloudflare's documentation of Email Service (Email Sending, in public beta since April 2026): one email is sent by a POST to its REST API with a token that has the Email Sending Write permission, and the API has no idempotency key. On the Workers Free plan an account sends only to its own verified addresses; the Workers Paid plan sends to anyone and includes 3,000 emails a month, then $0.35 a thousand. A new account's daily quota is "conservative" and has no number given; past it the API answers 429. Cloudflare keeps a log of each email (from, to, subject, status, times) for 31 days, and, while the domain's Email preview setting is on (it is for a new sending domain), the email's body and headers for about seven days. An address that bounced for good or complained goes on a suppression list, which the dashboard can edit. Where the processing happens is not stated.

## Defaults chosen without asking

Each is the plan's choice where no question was asked. Any can change.

- A resigned player's empire is removed, not handed to anyone; a finished wonder passes to the nearest rival.
- The device key is kept apart from the settings and sent only to the official server.
- The emailed link signs in only the browser that asked, and shows the code anywhere else.
- A code is 6 digits, lasts ten minutes and five tries; the sign-in limits above.
- A signed-in player confirms deletion with a fresh code; a guest's is immediate.
- Signing out starts a fresh guest. Changing the address is offered.
- A match that stops undecided within two minutes is not kept.
- A single-player match where the console changed something is marked and left out of the totals.
- Timeline samples every 30 seconds; replay hashes every 10.
- Single-player replays are not kept.
- "Download my data".
- No bans, no reporting of players, no name filter: with guest accounts free to make, a ban holds nobody.
- The stats page shows counts from the account tables and never a name or an address.

## Limits and risks

- **Replays end with updates**, as explained above. This is the plan's weakest promise and the notice in the viewer must be plain about it.
- **Replay size and replay speed** were measured in step 1: about 6 KB a player-hour, replayed natively at over a hundred times real time. A replay past 4 MB is not kept; no real match comes near it.
- **One release is a long branch.** The game's `main` moves under it, so it is merged in often. The protocol bump means the browser game, the server and the desktop release must go out close together.
- **A guest's history is only as safe as the key.** Clearing a browser's data, or losing the file, loses the way in; the entries sit unreachable until the year is up. The Profile page says so, under Account, and offers sign-in as the cure.
- **A stolen key reads a history.** It cannot delete a signed-in account or change its address without the email.
- **Sign-in email can land in spam**, and the free plan's 100 a day is a hard ceiling until the paid plan.
- **Single-player entries are the player's own word.** Nobody else sees them, and they must never feed a rating.
- **The database now holds addresses.** A leak exposes every signed-in player's address, by the decision to keep them as they are.
- **While the database is away**, matches go on; sign-in and the match history say they are unavailable; finished matches wait in memory and are lost if the server restarts first.
- **The same account twice in one match** (two tabs of one browser) records two seats for one account; History shows the match once.
- **A self-hosted server** records nothing to accounts, since the key is never sent to it.

## Left for later

Ratings and leaderboards; reserved names; friends; public profiles; history on the website; single-player replays; replays that survive updates; sign-in by Discord or Google; moderation.
