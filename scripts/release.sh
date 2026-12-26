#!/usr/bin/env bash
# Upload packages, or publish a tagged version after verifying its downloads.
set +x
set -euo pipefail
cd "$(dirname "$0")/.."
root=$PWD
repo=Exocore-Organization/ExoAlight
version=$(sed -n 's/^version = "\(.*\)"/\1/p' app/Cargo.toml)
tag="v$version"
build=false
dry_run=false
replace=false
publish=false
ssh_only=false
main_only=false
web=false
lease=

die() { echo "Error: $*" >&2; exit 1; }
for arg in "$@"; do
    case "$arg" in
        --build) build=true ;;
        --dry-run) dry_run=true ;;
        --replace) replace=true ;;
        --publish) publish=true ;;
        --web) web=true ;;
        --ssh-only) ssh_only=true ;;
        --push-main) main_only=true ;;
        --lease=*) lease=${arg#*=} ;;
        -h|--help)
            echo "Usage: bash scripts/release.sh [--build] [--dry-run] [--web] [--replace] [--publish | --ssh-only | --push-main] [--lease=OLD_SHA]"
            echo "--build builds i386/amd64 DEBs and all four Android ABIs (debug and release)."
            echo "Upload verified APKs, matching DEBs and checksums from target/dist to $repo $tag."
            echo "Use --dry-run for an offline preview, --replace to update changed assets."
            echo "--publish pushes main and its tag, then publishes a verified draft."
            echo "--web signs into GitHub CLI in the browser, ignoring token environment variables."
            echo "--push-main pushes only committed main to origin. No installers or GitHub API login required."
            echo "--ssh-only pushes main and its tag without creating a release or uploading files."
            echo "--lease=OLD_SHA permits a history change only at that exact remote commit."
            exit 0 ;;
        *) die "Unknown option $arg. See --help." ;;
    esac
done

if $main_only && { $ssh_only || $publish || $build || $web || $replace || [[ -n "$lease" ]]; }; then
    die "Use --push-main on its own or with --dry-run."
fi
if $build && ! $publish; then die "Use --build with --publish, optionally adding --dry-run."; fi
if $ssh_only && { $web || $publish || $replace; }; then
    die "Use --ssh-only separately from --web, --publish and --replace."
fi
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "Expected a stable version in app/Cargo.toml."
push_args=(--atomic)
if [[ -n "$lease" ]]; then
    { $publish || $ssh_only; } && [[ "$lease" =~ ^[a-f0-9]{7,40}$ ]] || die "Use --lease=OLD_SHA only with --publish or --ssh-only."
    expected=$(git rev-parse --verify "$lease^{commit}") || die "Unknown or ambiguous lease."
    push_args+=("--force-with-lease=refs/heads/main:$expected")
fi
push_refs() {
    git -C "$root" push "${push_args[@]}" origin refs/heads/main:refs/heads/main "refs/tags/$tag:refs/tags/$tag"
}
if $publish || $ssh_only || $main_only; then
    [[ $(git branch --show-current) == main ]] || die "Switch to main before pushing."
    if [[ -n $(git status --porcelain) ]]; then
        git status --short >&2
        die "Review and commit these changes before pushing main."
    fi
    [[ $(git remote get-url --push origin) == "git@github.com:$repo.git" ]] || die "Check the origin SSH URL."
    if $main_only; then
        if $dry_run; then
            echo "Offline preview only. Would push main at $(git rev-parse --short HEAD) to origin."
        else
            git push --no-follow-tags origin refs/heads/main:refs/heads/main
        fi
        exit 0
    fi
    git show-ref --verify --quiet "refs/tags/$tag" || die "Missing local tag. Run git tag -a $tag -m 'ExoAlight $tag' on the release commit."
    # Permit publishing fixes after tagging without moving the source tag.
    git merge-base --is-ancestor "refs/tags/$tag" HEAD &&
        git diff --quiet "refs/tags/$tag" HEAD -- . ':(exclude)scripts/release.sh' ':(exclude)docs/building.md' ||
        die "The tagged source for $tag must match main."
    if $ssh_only; then
        if $dry_run; then
            echo "Offline preview only. Would push main and $tag over SSH."
            exit 0
        fi
        push_refs
        echo "Pushed main and $tag. No release files uploaded."
        echo "Manual release: https://github.com/$repo/releases/new?tag=$tag"
        echo "Use docs/releases/$tag.md and attach the installers and checksums in target/dist."
        exit 0
    fi
    notes="$root/docs/releases/$tag.md"
    [[ -s "$notes" ]] || die "Missing release notes at $notes."
fi

# Versionless APK names can survive a previous release. Inspect the actual
# manifests and signing certificates even for uploads to an existing release.
for crate in raster shared tools; do
    grep -Fxq "version = \"$version\"" "$crate/Cargo.toml" || die "Version mismatch in $crate/Cargo.toml."
done
manifest=packaging/android/AndroidManifest.xml
grep -Fq "android:versionName=\"$version\"" "$manifest" || die "Android and Cargo versions differ."
code=$(sed -n 's/.*android:versionCode="\([0-9]*\)".*/\1/p' "$manifest")
[[ "$code" =~ ^[1-9][0-9]*$ ]] || die "Missing Android versionCode."
setup=false
source scripts/android-tools.sh
tools="$ANDROID_HOME/build-tools/${ANDROID_BUILD_TOOLS:-35.0.0}"
aapt="$tools/aapt2"
[[ -x "$aapt" && -x "$tools/apksigner" ]] || die "Install Android build-tools first."
if $build; then
    export EXOALIGHT_LOCAL_ONLY=0
    bash scripts/package-deb.sh --arch=x86
    bash scripts/package-apk.sh --setup --both --arch=all
fi
cd target/dist || die "Build the APK and DEB packages first."
shopt -s nullglob
apks=(*.apk)
debs=(exoalight_"${version}"-*_*.deb exoalight_"${version}"_*.deb)
(( ${#apks[@]} && ${#debs[@]} )) || die "Missing APK or DEB for $tag. Use --build --publish to build current packages."
files=("${apks[@]}" "${debs[@]}")
for arch in armv7 arm64 x86 x86_64; do
    for variant in debug release; do
        [[ -f "ExoAlight-$arch-$variant.apk" ]] || die "Missing $arch $variant APK. Build all four Android ABIs before release."
    done
done
for arch in amd64 i386; do
    [[ -f "exoalight_${version}-1_${arch}.deb" ]] || die "Missing $arch Debian package. Build both i386 and amd64 DEBs before release."
done
if $publish; then
    for required in ExoAlight-arm64-{release,debug}.apk APK-SHA256SUMS; do
        [[ -f "$required" ]] || die "Missing $required. Run scripts/package-apk.sh."
    done
fi
for file in "${files[@]}"; do
    [[ "$file" =~ ^[a-zA-Z0-9][a-zA-Z0-9._-]*$ && -f "$file" && ! -L "$file" && -s "$file" ]] ||
        die "Unsafe or empty package: $file"
    case "$file" in
        *.apk)
            unzip -tqq "$file" || die "Invalid APK: $file"
            case "$file" in
                ExoAlight-arm64-*) abi=arm64-v8a ;;
                ExoAlight-armv7-*) abi=armeabi-v7a ;;
                ExoAlight-x86-*) abi=x86 ;;
                ExoAlight-x86_64-*) abi=x86_64 ;;
                *) die "Unexpected APK architecture: $file" ;;
            esac
            unzip -Z1 "$file" | grep -Fx "lib/$abi/libcloudflared.so" >/dev/null ||
                die "Missing cloudflared in $file. Build the full APK."
            info=$("$aapt" dump badging "$file")
            [[ "$info" == *"native-code: '$abi'"* ]] || die "APK architecture mismatch in $file"
            package=org.exocore.exoalight
            case "$file" in
                ExoAlight-*-release.apk) package+=.release; apk_version=$version ;;
                ExoAlight-*-debug.apk) apk_version=$version-debug ;;
                *) die "Unexpected APK: $file" ;;
            esac
            [[ "$info" == *"package: name='$package'"* && "$info" == *"versionCode='$code'"* && "$info" == *"versionName='$apk_version'"* ]] ||
                die "$file has the wrong package or version."
            cert=$("$tools/apksigner" -J-enable-native-access=ALL-UNNAMED verify --print-certs "$file")
            if [[ "$apk_version" == "$version" ]]; then
                grep -Fxq "Signer #1 certificate SHA-256 digest: $(cat "$root/packaging/android/release-cert.sha256")" <<<"$cert" ||
                    die "Unexpected signing identity for $file."
            fi ;;
        *.deb)
            dpkg-deb --fsys-tarfile "$file" | tar -tf - | grep -Fx './usr/lib/exoalight/cloudflared' >/dev/null ||
                die "Missing cloudflared in $file. Build the full DEB."
            deb_version=$(dpkg-deb -f "$file" Version) || die "Invalid DEB: $file"
            deb_arch=$(dpkg-deb -f "$file" Architecture)
            [[ $(dpkg-deb -f "$file" Package) == exoalight && "$file" == "exoalight_${deb_version}_${deb_arch}.deb" &&
                ( "$deb_version" == "$version" || "$deb_version" == "$version-"* ) ]] ||
                die "$file has the wrong package, architecture or version." ;;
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
if $publish; then
    echo "Push main and $tag, then publish verified assets."
    if [[ -n "$lease" ]]; then echo "Permit rewriting main only at $expected."; fi
fi
if $dry_run; then
    echo "Offline preview only. No GitHub changes."
    exit 0
fi

for cmd in curl jq; do command -v "$cmd" >/dev/null || die "Install $cmd first."; done
if $web; then
    command -v gh >/dev/null || die "Install GitHub CLI first (Debian: sudo apt install gh), then rerun with --web."
    # Do not let an expired environment token override the new browser session.
    unset GH_TOKEN GITHUB_TOKEN
    login_args=(--hostname github.com --web --git-protocol ssh)
    if [[ $(gh auth login --help) == *--skip-ssh-key* ]]; then
        login_args+=(--skip-ssh-key)
    fi
    gh auth login "${login_args[@]}" || die "GitHub browser sign-in did not finish."
fi
token=${GH_TOKEN:-${GITHUB_TOKEN:-}}
if [[ -z "$token" ]] && command -v gh >/dev/null; then
    token=$(gh auth token --hostname github.com 2>/dev/null || true)
fi
if [[ -z "$token" && -t 0 ]] && ! $web; then
    read -rs -p "GitHub API token for $repo (not an SSH key, hidden): " token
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
status=$(request GET https://api.github.com/user -o /dev/null -w '%{http_code}' 2>/dev/null) || {
    case "$status" in
        401) die "GitHub rejected the API token (401). Run again with --web. SSH authenticates Git pushes separately." ;;
        403) die "GitHub denied API access (403). Check account permissions and organization policies." ;;
        *) die "Cannot check GitHub API login (HTTP ${status:-unknown}). Check the network." ;;
    esac
}
[[ "$status" == 200 ]] || die "Unexpected GitHub login response (HTTP $status)."
if $publish; then
    # Listing also finds unpublished drafts after an interrupted upload.
    releases=$(request GET "$api?per_page=100") || die "Cannot read GitHub releases."
    release=$(jq -ce --arg tag "$tag" '[.[] | select(.tag_name==$tag)] | if length>1 then error("duplicate release") else .[0] // {} end' <<<"$releases")
    if [[ "$release" != '{}' ]]; then
        jq -e '.draft and (.immutable|not)' <<<"$release" >/dev/null ||
            die "$tag is already published. Omit --publish to check its downloads."
        jq -e --rawfile notes "$notes" '.body==$notes' <<<"$release" >/dev/null ||
            die "An existing draft has different release notes. Review it on GitHub."
    fi
    push_refs
    if [[ "$release" == '{}' ]]; then
        payload=$(jq -cn --arg tag "$tag" --rawfile notes "$notes" \
            '{tag_name:$tag, name:("ExoAlight "+$tag), body:$notes, draft:true}')
        release=$(request POST "$api" -H 'Content-Type: application/json' --data "$payload") ||
            die "Could not create the draft for $tag."
    fi
else
    release=$(request GET "$api/tags/$tag") || die "Cannot read $page. Check the network, token and release."
fi
id=$(jq -er --arg tag "$tag" --argjson draft "$publish" \
    'select(.tag_name==$tag and .draft==$draft and (.immutable|not)) | .id | numbers' <<<"$release") ||
    die "Unexpected or immutable release for $tag."
upload="https://uploads.github.com/repos/$repo/releases/$id/assets"
rename_asset() {
    request PATCH "$api/assets/$1" -H 'Content-Type: application/json' \
        --data "$(jq -cn --arg name "$2" '{name:$name}')" >/dev/null
}

# Preflight all name conflicts before any asset uploads.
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
if $publish; then
    # Re-read the whole draft to catch interrupted replacements or unexpected assets.
    draft=$(request GET "$api/$id") || die "Cannot verify the draft."
    jq -e --arg tag "$tag" --argjson count "${#files[@]}" \
        '.draft and .tag_name==$tag and (.assets|length)==$count' <<<"$draft" >/dev/null ||
        die "Unexpected draft contents. Review the release on GitHub."
    for file in "${files[@]}"; do
        jq -e --arg name "$file" --arg digest "${hashes[$file]}" \
            'any(.assets[]; .name==$name and .state=="uploaded" and .digest==$digest)' <<<"$draft" >/dev/null ||
            die "Cannot verify $file in the draft."
    done
    result=$(request PATCH "$api/$id" -H 'Content-Type: application/json' \
        --data '{"draft":false,"prerelease":false,"make_latest":"true"}') || die "Could not publish $tag."
    jq -e --arg tag "$tag" '.tag_name==$tag and .draft==false' <<<"$result" >/dev/null ||
        die "Could not confirm publication of $tag."
fi
echo "Release assets verified: $page"
