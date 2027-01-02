#!/bin/sh
# An isolated engine may have no host mounts. Stage only the fixed public
# inputs and verify an existing copy without replacing files under a reader.
# The container shell expands the paths, not the launcher.
# shellcheck disable=SC2016
stage_web='
    cd /candidate
    mkdir /tmp/input
    tar xf - -C /tmp/input
    mkdir -p /tmp/input/web/node_modules
    if [ ! -e web ] && [ ! -e docs ] && [ ! -e locales.json ]; then
        mkdir .staging
        trap "rmdir .staging" EXIT
        cp -R /tmp/input/web /tmp/input/docs /tmp/input/locales.json .
    fi
    for part in web docs locales.json; do
        test ! -L "$part"
        diff -qr "/tmp/input/$part" "$part"
    done'

stage_fixed_web() (
    config=$(compose config --no-env-resolution --format json web) || exit
    web_image=$(printf '%s' "$config" | jq -er '.services.web.image | select(type=="string" and length>0)') || exit
    archive=$(mktemp "$APP_DEV_STATE/web-archive.XXXXXXXX") || exit
    trap 'rm -f -- "$archive"' EXIT
    trap 'exit 130' INT TERM HUP
    git archive --format=tar "$1" -- web docs locales.json >"$archive" || exit
    docker run --rm -i --network none -v "$APP_DEV_SOURCE:/candidate" \
        --entrypoint /bin/sh "$web_image" -ec "$stage_web" <"$archive"
)

# Measure the running database's volume, not the workstation's free space.
check_database_space() {
    usage=$(compose exec -T mongo df -Pk /data/db) || return
    free=$(printf '%s\n' "$usage" | awk 'NR==2 && $4 ~ /^[0-9]+$/ && $6=="/data/db" {print $4}')
    if [ -z "$free" ] || [ "$free" -lt "$1" ]; then
        echo "MongoDB volume has ${free:-unknown} KiB available. Need $1 KiB. Use APP_DEV_BUILD_CONTEXT for a separate local build." >&2
        return 2
    fi
}

build_local_api() (
    tag="${COMPOSE_PROJECT_NAME}-api:dev"
    file="$PWD/infra/local/api.Dockerfile"
    ctx=${APP_DEV_BUILD_CONTEXT:-}
    if [ -z "$ctx" ]; then
        # A cold build exhausted this shared disk at ~3 GiB of headroom.
        check_database_space 4194304 || exit
        "$@" build --load -f "$file" -t "$tag" "$APP_DEV_SOURCE"
        exit
    fi
    build_socket=$(docker context inspect "$ctx" --format '{{.Endpoints.docker.Host}}') || exit
    case $build_socket in unix:///*) ;; *) echo 'Build context must use a local socket' >&2; exit 2 ;; esac
    live=$(docker info --format '{{.ID}} {{.Architecture}}') || exit
    builder=$(docker --context "$ctx" info --format '{{.ID}} {{.Architecture}}') || exit
    if [ -z "${builder%% *}" ] || [ -z "${live%% *}" ] ||
        [ "${builder%% *}" = "${live%% *}" ] || [ "${builder#* }" != "${live#* }" ]; then
        echo 'Use a separate local engine with the same architecture' >&2
        exit 2
    fi

    # Stage the complete image before import. A failed compiler must never
    # be masked by the exit code of the consumer of a pipeline.
    image=$(mktemp "$APP_DEV_STATE/image.XXXXXXXX") || exit
    trap 'rm -f -- "$image"' EXIT
    trap 'exit 130' INT TERM HUP
    DOCKER_CONTEXT="$ctx" "$@" build --builder "$ctx" \
        --output type=docker,dest=-,compression=uncompressed,force-compression=true \
        -f "$file" -t "$tag" "$APP_DEV_SOURCE" >"$image" || exit
    bytes=$(wc -c <"$image") || exit
    [ "$bytes" -gt 0 ] || exit 2
    # Allow for staging, unpacked layers and an extra copy during import.
    check_database_space "$((3 * ((bytes + 1023) / 1024)))" || exit
    docker image load <"$image"
)
