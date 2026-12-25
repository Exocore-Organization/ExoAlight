#!/usr/bin/env bash
# Attach the local Android and Debian builds to an existing ExoAlight release.
set +x
set -euo pipefail
cd "$(dirname "$0")/.."
repo=Exocore-Organization/ExoAlight
version=$(sed -n 's/^version = "\(.*\)"/\1/p' app/Cargo.toml)
tag="v$version"
dry_run=false
replace=false

die() { echo "Error: $*" >&2; exit 1; }
for arg in "$@"; do
    case "$arg" in
        --dry-run) dry_run=true ;;
        --replace) replace=true ;;
        -h|--help)
            echo "Usage: bash scripts/release.sh [--dry-run] [--replace]"
            echo "Upload all APKs, DEBs and checksums from target/dist to $repo $tag."
            echo "Use --dry-run for an offline preview, --replace to update changed assets."
            exit 0 ;;
        *) die "Unknown option $arg. See --help." ;;
    esac
done

[[ -n "$version" ]] || die "Missing version in app/Cargo.toml."
cd target/dist || die "Build the APK and DEB packages first."
shopt -s nullglob
apks=(*.apk)
debs=(*.deb)
(( ${#apks[@]} && ${#debs[@]} )) || die "Expected both APK and DEB files in target/dist."
files=("${apks[@]}" "${debs[@]}")
for file in "${files[@]}"; do
    [[ "$file" =~ ^[a-zA-Z0-9][a-zA-Z0-9._-]*$ && -f "$file" && ! -L "$file" && -s "$file" ]] ||
        die "Unsafe or empty package: $file"
    case "$file" in
        *.apk) unzip -tqq "$file" || die "Invalid APK: $file" ;;
        *.deb) dpkg-deb --info "$file" >/dev/null || die "Invalid DEB: $file" ;;
    esac
done

tmp=$(mktemp -d ../release.XXXXXXXX)
trap 'rm -rf "$tmp"' EXIT
sha256sum -- "${files[@]}" > "$tmp/SHA256SUMS"
if [[ -e APK-SHA256SUMS ]]; then
    [[ -f APK-SHA256SUMS && ! -L APK-SHA256SUMS ]] || die "Invalid APK-SHA256SUMS."
    # Check only known APK names. Never follow paths from a supplied checksum file.
    sha256sum -- "${apks[@]}" | cmp - APK-SHA256SUMS || die "APK checksums differ. Rebuild the APKs."
    files+=(APK-SHA256SUMS)
fi
mv -T "$tmp/SHA256SUMS" SHA256SUMS
files+=(SHA256SUMS)
page="https://github.com/$repo/releases/tag/$tag"
echo "Release: $page"
printf '  %s\n' "${files[@]}"
if $dry_run; then
    echo "Offline preview only. No GitHub changes."
    exit 0
fi

for cmd in curl jq; do command -v "$cmd" >/dev/null || die "Install $cmd first."; done
token=${GH_TOKEN:-${GITHUB_TOKEN:-}}
if [[ -z "$token" ]] && command -v gh >/dev/null; then
    token=$(gh auth token --hostname github.com 2>/dev/null || true)
fi
if [[ -z "$token" && -t 0 ]]; then
    read -rs -p "GitHub token for $repo (Contents: write, hidden): " token
    echo
fi
[[ -n "$token" && "$token" != *[[:space:]]* ]] ||
    die "Use gh auth login or set GH_TOKEN with Contents write access to $repo."

api="https://api.github.com/repos/$repo/releases"
# Keep the token off the command line and never forward it through redirects.
request() {
    local method=$1 url=$2
    shift 2
    printf 'Authorization: Bearer %s\n' "$token" |
        curl -q --silent --show-error --fail-with-body --connect-timeout 15 \
            -H @- -H 'Accept: application/vnd.github+json' -X "$method" "$@" "$url"
}
release=$(request GET "$api/tags/$tag") || die "Cannot read $page. Check the network, token and release."
id=$(jq -er --arg tag "$tag" 'select(.tag_name==$tag and (.draft|not) and (.immutable|not)) | .id | numbers' <<<"$release") ||
    die "Expected a published, editable release for $tag."
upload="https://uploads.github.com/repos/$repo/releases/$id/assets"
rename_asset() {
    request PATCH "$api/assets/$1" -H 'Content-Type: application/json' \
        --data "$(jq -cn --arg name "$2" '{name:$name}')" >/dev/null
}

# Preflight all name conflicts before any remote writes.
declare -A existing hashes
pending=()
for file in "${files[@]}"; do
    hash=$(sha256sum -- "$file")
    hashes[$file]="sha256:${hash%% *}"
    old=$(jq -c --arg name "$file" '.assets[] | select(.name==$name)' <<<"$release")
    if [[ -n "$old" ]]; then
        if jq -e --arg digest "${hashes[$file]}" '.state=="uploaded" and .digest==$digest' <<<"$old" >/dev/null; then
            echo "Already uploaded: $file"
            continue
        fi
        $replace || die "$file already exists with different or unknown content. Review and rerun with --replace."
        existing[$file]=$(jq -er '.id | numbers' <<<"$old")
    fi
    pending+=("$file")
done

for file in "${pending[@]}"; do
    name=$file
    previous=${existing[$file]:-}
    if [[ -n "$previous" ]]; then name="$file.pending-${tmp##*.}"; fi
    echo "Uploading $file"
    # Stream the file from disk and check GitHub's digest before replacing anything.
    result=$(request POST "$upload?name=$name" -H 'Content-Type: application/octet-stream' \
        --upload-file "$file") || die "Failed to upload $file. Check the release before retrying."
    new=$(jq -er --arg name "$name" --arg digest "${hashes[$file]}" \
        'select(.state=="uploaded" and .name==$name and .digest==$digest) | .id | numbers' <<<"$result") ||
        die "GitHub could not confirm the checksum of $name."
    if [[ -n "$previous" ]]; then
        backup="$file.previous-$previous"
        rename_asset "$previous" "$backup" || die "Could not move $file. The verified upload is $name."
        if ! rename_asset "$new" "$file"; then
            rename_asset "$previous" "$file" || die "Check $backup and $name on GitHub."
            die "Restored $file. The verified upload is $name."
        fi
        request DELETE "$api/assets/$previous" >/dev/null || die "Updated $file. Could not remove $backup."
    fi
done
echo "Release assets verified: $page"
