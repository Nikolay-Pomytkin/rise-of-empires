# Signing update feeds and publishing desktop releases

[Release](../.github/workflows/release.yml) builds all four desktop channels
from one commit. Merge a version bump into `main` to publish. The workflow
creates the tag when it publishes the complete draft. All four update feeds
share one Ed25519 key pair across releases, starting with the first release
of full packages.

The game uses the feed signature and package hashes to verify updates.
Windows ships without Authenticode. On macOS, both the initial download
and updates use a local ad hoc signature for Apple silicon. Neither platform
needs a publisher certificate or notarization service. Players may see an
operating system warning on first launch.

## Configure GitHub Actions

Set `ROE_UPDATE_PUBLIC_KEY` as a **repository variable**. Use the 32 raw bytes
of an Ed25519 public key encoded as 64 hex characters on a single line. The
build embeds this value in the native client. Planning and publication also
use it to check signatures.

Restrict the **desktop-release** environment to the `main` branch. Set
`ROE_UPDATE_SIGNING_KEY` as an **environment secret** there. Use the matching
unencrypted Ed25519 private key in PEM format with its header, footer and
line breaks intact.

Keep the private feed key out of the checkout, build jobs and logs. The
publish step alone receives it. The workflow uses its GitHub token with
`contents: write` only for publication.

For a **new** feed, generate its key once on a trusted machine in a protected
directory outside the checkout. Back up the private key securely. These
commands use OpenSSL 3 or newer and print only the public value.

```bash
umask 077
openssl genpkey -algorithm ED25519 -out roe-ed25519.pem
openssl pkey -in roe-ed25519.pem -pubout -outform DER |
  python3 -c 'import sys; print(sys.stdin.buffer.read()[-32:].hex())'
```

Existing installs trust their compiled key. Changing the repository variable
alone cuts them off from new updates and fails verification of earlier feeds.
Plan a client trust transition before rotating keys. If the signing key is
lost, distribute a fresh installation through an independently trusted channel.

## Rehearse and verify

Run **Release** manually with **publish** unchecked to build the game and
packages without publishing. This works with neither key configured.
Without the public key, the client disables managed updates. To test a
complete upgrade, follow the [private rehearsal](native-updates.md#private-rehearsal).

From the checkout root, `bash scripts/test-release.sh` tests the whole
publication sequence with temporary keys and a local GitHub stand-in.
It needs Git, Python 3.9+ and OpenSSL 3+ on Linux or macOS. Set `OPENSSL`
to the executable path if the system default is LibreSSL.

Each packaging job writes one reduced Velopack index and the current
version's full and optional delta packages to `dist/release`. To check one
trial before signing its feed, substitute its channel and workspace version below.

```bash
python3 scripts/update_feed.py check dist/release win-x64 0.2.0
```

To exercise signing locally, use a disposable copy of the trial directory
and a temporary test key pair. Set the two `ROE_UPDATE_*` variables in the
test environment. The `sign` command rewrites the index in place and adds its
detached signature. Production publication signs fresh indexes separately.

```bash
python3 scripts/update_feed.py sign dist/trial-copy win-x64 0.2.0
python3 scripts/update_feed.py verify dist/trial-copy win-x64 0.2.0
```

To verify an existing release offline, place `releases.win-x64.json`,
`releases.win-x64.json.sig` and its full `.nupkg` in the same directory. Run
`verify` with the production **public** key and the version without the tag's
`v`. The verifier checks a delta too if it is present.

## Publish and recover

Only runs from `main` can use the signing key. If a version reached `main`
without a release and has no tag yet, select `main` in **Actions → Release →
Run workflow** and enable **publish**. Leave tag creation to this workflow.
An independently pushed tag can start a build, but its run cannot sign the
feeds, and the existing tag prevents a fresh manual publication.

The Ubuntu publish job merges all four channel artifacts into
`dist/releases`. With GitHub CLI, `GH_TOKEN`, `GITHUB_REPOSITORY`,
`GITHUB_SHA`, the signing key and pinned public key, it runs
`bash scripts/release.sh publish "$TAG" dist/releases`. This command writes
to GitHub. Use the workflow for real releases.

Each signed index binds the channel, workspace version, multiplayer
`PROTOCOL_VERSION`, package names, sizes and SHA-256 hashes, plus a
`Downloads` map of the six public archive and AppImage names to their SHA-256
hashes. A delta index also records the base version in `DeltaFrom` and the
full package's uncompressed file digest in `ContentSHA256`. The client checks
the raw 64-byte Ed25519 signature against the exact JSON response bytes.

Publication creates a draft, uploads the files and checks the
[GitHub asset names, sizes, upload states and digests](https://docs.github.com/en/rest/releases/assets#upload-a-release-asset)
against all expected files before publishing. If an upload fails, rerun the
same workflow on the same commit. It reuses matching draft files and
replaces incomplete or changed ones. A draft from another commit or one with
unexpected files requires investigation.

Avoid publishing an empty release through GitHub's Releases page. A public
release is verified and left untouched. If it is incomplete or damaged,
correct the problem and ship a higher version. Never overwrite the published
files referenced by a signed feed.
