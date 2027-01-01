#!/usr/bin/env bash
set -euo pipefail

dist=${1:?Expected the release artifact directory}
release_api="repos/${GITHUB_REPOSITORY:?}/releases/${RELEASE_ID:?}"
tag=${RELEASE_TAG:?}
assets=(salty.exe salty-linux-pgo)
if [[ -s "$dist/salty-linux-bolt" ]]; then
    assets+=(salty-linux-bolt)
fi
files=()
for asset in "${assets[@]}"; do
    path="$dist/$asset"
    if [[ ! -s "$path" ]]; then
        printf 'Required release file is missing or empty: %s\n' "$asset" >&2
        exit 1
    fi
    files+=("$path")
done

gh api "$release_api" | jq -e --arg tag "$tag" --arg commit "${RELEASE_COMMIT:?}" \
    '.draft and .tag_name == $tag and .target_commitish == $commit' >/dev/null
test "$(gh api "repos/$GITHUB_REPOSITORY/commits/$tag" --jq .sha)" = "$RELEASE_COMMIT"
gh release upload "$tag" --repo "$GITHUB_REPOSITORY" --clobber "${files[@]}"
uploaded=$(gh api "$release_api/assets")
for path in "${files[@]}"; do
    digest=$(sha256sum < "$path")
    jq -e --arg name "${path##*/}" --arg digest "sha256:${digest%% *}" \
        'any(.[]; .name == $name and .state == "uploaded" and .digest == $digest)' \
        <<< "$uploaded" >/dev/null
done
test "$(gh api "repos/$GITHUB_REPOSITORY/commits/$tag" --jq .sha)" = "$RELEASE_COMMIT"
gh release edit "$tag" --repo "$GITHUB_REPOSITORY" --verify-tag --draft=false
