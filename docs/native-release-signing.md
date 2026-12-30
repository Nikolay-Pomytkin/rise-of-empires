# Signing and publishing desktop releases

[Release](../.github/workflows/release.yml) builds all four desktop channels
from one commit. A version bump on `main` or a matching pushed `vX.Y.Z` tag
starts publication. A manual run without **publish** builds trial artifacts without production keys.
A first release needs all signing credentials, even when there is no previous
package for a delta.

## Configure GitHub Actions

Set `ROE_UPDATE_PUBLIC_KEY` as a **repository variable**. Use the 32 raw bytes
of an Ed25519 public key encoded as 64 hex characters on a single line. The
build embeds this value in the native client. Planning and publication also
use it to check signatures.

Restrict the **desktop-release** environment to trusted release refs and
configure the following environment secrets before shipping.

| Job | Secret | Value |
| --- | --- | --- |
| Publish | `ROE_UPDATE_SIGNING_KEY` | Matching unencrypted Ed25519 private key in PEM format, including its header, footer and line breaks |
| Windows packaging | `ROE_WINDOWS_SIGNING_METADATA` | Azure Trusted Signing metadata JSON for the account and certificate profile |
| Windows packaging | `AZURE_TENANT_ID`, `AZURE_CLIENT_ID`, `AZURE_CLIENT_SECRET` | Credentials for a principal allowed to sign with that profile |
| macOS packaging | `ROE_MAC_CERTIFICATE`, `ROE_MAC_CERTIFICATE_PASSWORD` | Base64 PKCS#12 export of the Developer ID Application certificate and private key, and its password |
| macOS packaging | `ROE_MAC_IDENTITY` | Developer ID Application signing identity |
| macOS packaging | `ROE_MAC_NOTARY_KEY`, `ROE_MAC_NOTARY_KEY_ID`, `ROE_MAC_NOTARY_ISSUER` | Base64 App Store Connect API key file, key ID and issuer ID for notarization |

Keep the private feed key out of the checkout, build jobs and logs. The
publish step alone receives it. The **desktop-trial** environment needs no
signing credentials. The workflow uses its GitHub token with `contents: write`
only for publication.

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

From the checkout root, `bash scripts/test-release.sh` tests the whole
publication sequence with temporary keys and a local GitHub stand-in.
It needs Git, Python 3.9+ and OpenSSL 3+ on Linux or macOS. Set `OPENSSL`
to the executable path if the system default is LibreSSL.

Each packaging job writes one reduced Velopack index and the current
version's full and optional delta packages to `dist/release`. To check one
unsigned trial, substitute its channel and workspace version below.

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

The Ubuntu publish job merges all four unsigned artifacts into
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
