#!/usr/bin/env bash
# Give vpk a temporary signing keychain and notary profile on a release runner.
set -euo pipefail
: "${ROE_MAC_CERTIFICATE:?missing base64 Developer ID Application PKCS12}"
: "${ROE_MAC_CERTIFICATE_PASSWORD:?missing certificate password}"
: "${ROE_MAC_IDENTITY:?missing Developer ID Application identity}"
: "${ROE_MAC_NOTARY_KEY:?missing base64 App Store Connect API key}"
: "${ROE_MAC_NOTARY_KEY_ID:?missing API key ID}"
: "${ROE_MAC_NOTARY_ISSUER:?missing API issuer ID}"
umask 077
tmp=$(mktemp -d)
keychain="$tmp/release.keychain-db"
cleanup() {
  security delete-keychain "$keychain" || true
  rm -rf "$tmp"
}
trap cleanup EXIT
password=$(openssl rand -hex 32)
security create-keychain -p "$password" "$keychain"
security set-keychain-settings -lut 21600 "$keychain"
security unlock-keychain -p "$password" "$keychain"
printf '%s' "$ROE_MAC_CERTIFICATE" | base64 -D > "$tmp/cert.p12"
security import "$tmp/cert.p12" -k "$keychain" -P "$ROE_MAC_CERTIFICATE_PASSWORD" -T /usr/bin/codesign
security set-key-partition-list -S apple-tool:,apple:,codesign: -s -k "$password" "$keychain"
printf '%s' "$ROE_MAC_NOTARY_KEY" | base64 -D > "$tmp/auth.p8"
xcrun notarytool store-credentials roe --keychain "$keychain" --key "$tmp/auth.p8" \
  --key-id "$ROE_MAC_NOTARY_KEY_ID" --issuer "$ROE_MAC_NOTARY_ISSUER"
rm "$tmp/cert.p12" "$tmp/auth.p8"
unset ROE_MAC_CERTIFICATE ROE_MAC_CERTIFICATE_PASSWORD ROE_MAC_NOTARY_KEY
# The default vpk entitlements are for a .NET JIT. The native game needs none.
printf '%s\n' '<?xml version="1.0" encoding="UTF-8"?>' \
  '<plist version="1.0"><dict/></plist>' > "$tmp/game.entitlements"
"$@" --signAppIdentity "$ROE_MAC_IDENTITY" --signEntitlements "$tmp/game.entitlements" \
  --keychain "$keychain" --notaryProfile roe
