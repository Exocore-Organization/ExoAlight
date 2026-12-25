#!/bin/bash
# One-time initialization on the signing machine. Never replace an existing key.
set -euo pipefail
umask 077
dir="$HOME/.local/share/ExoAlight/signing"
config="$HOME/.config/ExoAlight"
mkdir -p "$dir" "$config"
key="$dir/release.p12"
pass="$config/release.pass"
if [[ -e "$key" || -e "$pass" || -L "$key" || -L "$pass" ]]; then
    echo "Release credentials already exist. Restore a matching backup if a file is missing." >&2
    exit 1
fi
tmp=$(mktemp -d "$dir/init.XXXXXXXX")
trap 'rm -rf "$tmp"' EXIT
openssl rand -hex 32 > "$tmp/pass"
keytool -genkeypair -storetype PKCS12 -keystore "$tmp/key" -alias exoalight \
    -keyalg RSA -keysize 3072 -validity 15000 -dname "CN=ExoAlight Release" \
    -storepass:file "$tmp/pass"
# Create both files exclusively even if another build started meanwhile.
(set -C; cat "$tmp/pass" > "$pass")
ln "$tmp/key" "$key"
echo "Release identity created. Keep private backups of $key and $pass separately."
