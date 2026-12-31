# Desktop updates and multiplayer compatibility

Ship one coordinated [Velopack](https://docs.velopack.io/getting-started/rust) release for direct downloads. The game stays playable offline. Only a compatible client can enter a multiplayer lobby.

**Migration.** Players on 0.17.0 or older need to download the first managed build once. Install into a fresh folder or replace the macOS app. Do not unpack a portable ZIP over the old game. Keep the existing user data directory. Linux players who want manual updates can keep using tarballs. A future Steam build should leave the Cargo feature off.

## One release, six parts

| Part | What ships | What to prove before shipping |
| --- | --- | --- |
| Windows x64 | Portable ZIP with a top-level launcher, updater, current game, assets and notices | Extract to a writable path with spaces. Start with the launcher and check all three Authenticode signatures. |
| Main menu | Check on startup, Download, progress, Later, Restart & play and Retry. Automatic downloads are opt-in under Settings → Privacy. | No forced restart. Defer, reopen, verify the staged update, then play a Quick Battle and resume a saved campaign. |
| Publishing | A single GitHub draft with four signed feeds, their packages, and all six player downloads | Test interrupted uploads, wrong key, wrong protocol, wrong architecture and changed bytes. Publish only after GitHub reports every expected name, size and digest. |
| macOS | ZIP of the universal app, retaining the bundle identifier and Resources layout | Verify Developer ID signatures and notarization, launch on Apple silicon and Intel, try both Applications folders and declining permission. |
| Linux | x64 and ARM64 AppImages plus the two manual tarballs | Test the writable AppImages on each architecture and the Ubuntu 22.04 baseline. Check assets and licenses. |
| Smaller updates | A full package per channel plus an adjacent delta when a prior managed release exists | Apply A → B → C, skip B, then corrupt the patch. Confirm fallback to a verified full package. Record bytes transferred, time and peak disk use. |

All four channels must pass together. The first managed release has no previous managed base. Portable installs can also lack a cached full package, so the first update can be a full download. A series of missed releases needs only the latest full package.

## Multiplayer decision

The version players see and the wire protocol are independent. A matchmaking server can supply a protocol number only. The signed feed determines which files the client can install.

| When the player opens Multiplayer | Result |
| --- | --- |
| Official server reports the same protocol | Enable Connect, even if a newer release exists. Refresh a successful check after one minute. |
| Server is ahead | Block Connect. Update returns to the main menu and checks for a newer signed build for this platform with the exact required protocol, even when startup checks are off. |
| No matching build is published | Offer Check again and Later. The player can still use single-player. |
| Server is behind | Explain that the server needs updating. Allow retry or another server. Never downgrade. |
| Health check fails or is malformed | Fail closed for this server. Allow Retry, switch or Back. |
| Custom server or a deployment between check and connect | Enforce the WebSocket handshake. A version refusal ends the connection, including on reconnect. |

The official check is an anonymous, bounded request to the existing `/healthz` endpoint. It runs when visiting the connection form. The check sends no account token or player name. Other servers need no HTTP endpoint. Reopening Multiplayer after restart checks again. The web client keeps its reload flow.

**Release coordination.** When changing `protocol::PROTOCOL_VERSION`, include a native version bump, build client and server from the same revision, and coordinate the web and server cutover with publication. Confirm the live health response agrees with the four signed indexes before announcing availability. Server deployment is independent of GitHub Releases. If the server goes first, out-of-date native players will have to wait for the matching build. This feature neither deploys the server nor changes its handshake.

## Trust and recovery

The draft pins both the Velopack Rust SDK and its packaging CLI to prerelease `1.3.39-g8d2844f`. Stable `1.2.161` requires the vulnerable 8.x line of `zip`. Recheck for a stable pair that supports `zip` 9 before the first managed release. Upgrade the SDK and CLI together and repeat the platform tests below whenever the pin changes.

The release client verifies the exact bytes of `releases.<channel>.json` with the pinned Ed25519 public key before reading package metadata. Downloads use the project's versioned GitHub Release path. The worker checks package length and SHA-256. A rebuilt delta may have different ZIP compression, so it also accepts the signed digest of the sorted file contents. A bad or missing patch falls back to the full package. Cached files are checked again before restart.

The game calls Velopack before initializing Bevy, with startup auto-apply disabled. Restart & play rechecks the files, asks the helper to wait for a normal exit and lets Bevy run its exit handlers. Leaving the menu while verification is pending cancels the restart. If the helper cannot start, the player stays in the menu and can retry or open downloads.

See [keys, signing and draft recovery](native-release-signing.md). Production requires working Windows, Apple and feed signing credentials. A trial workflow run does not use production signing keys. On macOS the trial ZIP receives a local ad hoc signature so its helper can run. Trial update packages lack an Apple signature. Use a disposable profile for the headless apply check and reserve the full relaunch and Gatekeeper checks for Apple-signed builds.

## Private rehearsal

1. Install the pinned CLI with `dotnet tool install vpk --version 1.3.39-g8d2844f --tool-path .vpk` and add that folder to PATH. Use zstd on Unix and squashfs-tools on Linux. Run `python3 scripts/pack-velopack-test.py win-x64` or substitute `osx-universal`, `linux-x64` or `linux-arm64`. This checks tiny packages and reconstructed files without launching the game.
2. Use disposable machines, profiles, signing keys and a local server. Build three distinct workspace versions with `cargo build --locked -p client --features native-updater` using the disposable public key in `ROE_UPDATE_PUBLIC_KEY`. Set `ROE_UPDATE_REHEARSAL_DIR` at **compile time** to the same absolute local feed folder for all builds. Set `RISE_SERVER_URL` to the test server. The local feed path is available only with debug assertions. Keep production keys away from trial builds.
3. Pack each binary and its assets with `python3 scripts/pack-velopack.py pack CHANNEL VERSION BINARY ASSETS OUTPUT`. Use separate output directories. For B and C, add `--test-base PREVIOUS_VERSION PREVIOUS_OUTPUT`. Build all packages before signing the test feeds. Use the matching source revision for each protocol.
4. [Sign a copy](native-release-signing.md#rehearse-and-verify) of each test feed on a machine with OpenSSL 3. Put the index, signature and packages in the local feed folder. Start A with B available. Exercise Later, restart, then expose C. Repeat from A with only C available. Test with the network disabled and check that the helper starts the new version with the same settings, licenses and saves.
5. Exercise the decision table, including changing the server during connection, switching servers and a build whose protocol is one higher than requested. Disable startup checks and verify that Multiplayer still offers an explicit check. Review failures and platform signatures before approving a production release.
