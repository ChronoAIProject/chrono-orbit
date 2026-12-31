#!/bin/sh
# Pin both downloads before executing either client.
fetch() {
    dest="$LAB_STATE/bin/$1"
    if [ ! -f "$dest" ]; then
        curl --proto '=https' --proto-redir '=https' -fsSL --max-time 180 "$2" -o "$dest.part" || return
        printf '%s  %s\n' "$3" "$dest.part" | shasum -a 256 -c - || return
        chmod 700 "$dest.part" || return
        mv "$dest.part" "$dest" || return
    fi
    printf '%s  %s\n' "$3" "$dest" | shasum -a 256 -c -
}

clients() {
    [ "$(uname -sm)" = 'Darwin arm64' ] || fail 'this profile requires Apple Silicon'
    fetch k3d https://github.com/k3d-io/k3d/releases/download/v5.9.0/k3d-darwin-arm64 \
        fe106541d5d0a3f18debcd4d432a16f8c0ce3e6ddc06f8fbb6f696a122313e00 || return
    fetch kubectl https://dl.k8s.io/release/v1.35.0/bin/darwin/arm64/kubectl \
        cf699c56340dc775230fde4ef84237d27563ea6ef52164c7d078072b586c3918
}
