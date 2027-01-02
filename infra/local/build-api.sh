#!/bin/sh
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
