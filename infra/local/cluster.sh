#!/bin/sh
set -eu
umask 077
case ${1:-up} in
    capacity-sample) exec sh infra/local/capacity.sh ;;
    restore-drill) exec sh infra/local/restore.sh ;;
    lab-selftest)
        sh infra/local/lab/test.sh
        sh infra/local/lab/identity/test.sh
        sh infra/local/lab/network/test.sh
        exec sh infra/local/lab/storage/test.sh ;;
esac
common=$(git rev-parse --path-format=absolute --git-common-dir)
case ${1:-up} in
    lab-*)
        mkdir -p "$common/chrono-app/reliability"
        locks=$common/chrono-app/reliability
        action=${1#lab-}
        set -- sh infra/local/lab/lab.sh "$action"
        case $action in
            guild-runner) exec lockf -t 0 "$locks/runner.lock" "$@" ;;
            guild-check|guild-order|guild-offline|guild-result) ;;
            *) set -- lockf -t 0 "$locks/runner.lock" "$@" ;;
        esac
        exec lockf -t 0 "$locks/run.lock" "$@" ;;
esac
case ${1:-up} in
    model-up|model-check|model-down)
        : "${APP_DEV_PORT_BASE:?model actions require an isolated local project}" ;;
    up|check|identity|down|purge|browser|login|guild-up|guild-check|guild-connect|guild-runner|guild-order|guild-result|guild-offline|guild-recovery) ;;
    web-only)
        : "${APP_DEV_PORT_BASE:?web-only requires isolated ports}" "${APP_DEV_REVISION:?specify a fixed revision}" ;;
    *) echo 'Expected up, check, identity, down, a model action or a guild action' >&2; exit 2 ;;
esac
. infra/local/ports.sh
compose_ports
if [ -n "${APP_DEV_PORT_BASE:-}" ]; then
    APP_DEV_STATE="$PWD/.chrono-harness/state/app-dev/$APP_DEV_PORT_BASE"
    project=$(printf '%s' "$APP_DEV_STATE" | git hash-object --stdin | cut -c1-12)
else
    APP_DEV_STATE="$common/chrono-app/dev-cluster"
    project=$(printf '%s' "$common" | git hash-object --stdin | cut -c1-12)
fi
export APP_DEV_STATE
export APP_DEV_SOURCE="$PWD"
export COMPOSE_FILE="$PWD/infra/local/compose.yaml" COMPOSE_PROJECT_NAME="chrono-app-$project"
mkdir -p "$APP_DEV_STATE/keys" "$APP_DEV_STATE/team"
if [ -f "$APP_DEV_STATE/context" ]; then
    DOCKER_CONTEXT=$(cat "$APP_DEV_STATE/context")
    export DOCKER_CONTEXT
fi
compose() {
    if command -v docker-compose >/dev/null 2>&1; then
        docker-compose "$@"
    else
        docker compose "$@"
    fi
}

if [ -n "${APP_DEV_PORT_BASE:-}" ]; then
    COMPOSE_FILE="$COMPOSE_FILE:$PWD/infra/local/guild-port.yaml"
    check_compose_target "${1:-up}"
fi
case ${1:-up} in
    model-*) exec lockf -t 0 "$APP_DEV_STATE/nyxbot.lock" sh infra/local/nyxbot.sh "$1" ;;
    down|purge)
        if [ -e "$APP_DEV_STATE/nyxbot.id" ]; then
            lockf -t 0 "$APP_DEV_STATE/nyxbot.lock" sh infra/local/nyxbot.sh model-down
        fi ;;
esac
case ${1:-up} in
    down) compose --profile guild down; exit ;;
    purge)
        [ -n "${APP_DEV_PORT_BASE:-}" ] && [ ! -L "$APP_DEV_STATE" ] ||
            { echo 'Only isolated project state can be purged' >&2; exit 2; }
        compose --profile guild down --volumes
        rm -r "$APP_DEV_STATE"
        exit ;;
    browser) exec sh infra/local/login.sh browser ;;
    login) exec sh infra/local/login.sh ;;
    guild-*)
        [ -n "${APP_DEV_PORT_BASE:-}" ] || { echo 'Guild needs an isolated APP_DEV_PORT_BASE' >&2; exit 2; }
        [ -s "$APP_DEV_STATE/api.env" ] || { echo 'Start app-dev identity first' >&2; exit 2; }
        . infra/local/guild.sh
        guild_action "$1"
        exit ;;
esac

. infra/local/build-api.sh
if [ -n "${APP_DEV_REVISION:-}" ]; then
    [ -n "${APP_DEV_PORT_BASE:-}" ] || { echo 'A fixed candidate needs isolated ports' >&2; exit 2; }
    rev=$(git rev-parse --verify --end-of-options "$APP_DEV_REVISION^{commit}")
    [ "$rev" = "$APP_DEV_REVISION" ] || { echo 'Specify a full commit ID' >&2; exit 2; }
    APP_DEV_SOURCE="$APP_DEV_STATE/build-$rev"
    if [ ! -d "$APP_DEV_SOURCE" ]; then
        source_dir=$(mktemp -d "$APP_DEV_STATE/input.XXXXXX")
        git archive --format=tar --output="$source_dir/context.tar" "$rev" -- \
            .dockerignore api/Cargo.toml api/Cargo.lock api/src app.config.json locales.json web docs
        tar -xf "$source_dir/context.tar" -C "$source_dir"
        rm "$source_dir/context.tar"
        mv "$source_dir" "$APP_DEV_SOURCE"
    fi
    echo "Orbit build input $rev"
fi
# The read-only web bind needs a mount point for the container-owned modules.
mkdir -p "$APP_DEV_SOURCE/web/node_modules"
if [ -n "${APP_DEV_REVISION:-}" ] && [ "${1:-up}" != identity ]; then
    stage_fixed_web "$rev"
fi
if [ "${1:-up}" = web-only ]; then
    compose up -d --no-deps --wait --wait-timeout 180 web
    exit
fi
if [ ! -s "$APP_DEV_STATE/nyxid.env" ]; then
    key=$(openssl rand -hex 32)
    printf 'ENCRYPTION_KEY=%s\n' "$key" >"$APP_DEV_STATE/nyxid.env"
    if [ -n "${APP_DEV_PORT_BASE:-}" ]; then
        echo NYXID_PROXY_ALLOW_DEV_LOOPBACK=true >>"$APP_DEV_STATE/nyxid.env"
    fi
fi
if [ ! -s "$APP_DEV_STATE/api.env" ] && ! grep -q '^NYXID_ADMIN_SETUP_SECRET=' "$APP_DEV_STATE/nyxid.env"; then
    operator=$(openssl rand -hex 32)
    printf 'NYXID_ADMIN_SETUP_SECRET=%s\n' "$operator" >>"$APP_DEV_STATE/nyxid.env"
fi
[ -f "$APP_DEV_STATE/api.env" ] || touch "$APP_DEV_STATE/api.env"
compose up -d --wait --wait-timeout 150 nyxid-web redis
if [ ! -s "$APP_DEV_STATE/api.env" ]; then
    sh infra/local/setup.sh
fi
echo "NyxID http://localhost:$NYX_WEB_PORT"
if [ "${1:-up}" = identity ]; then exit 0; fi
action=${1:-up}
if command -v docker-buildx >/dev/null 2>&1; then
    set -- docker-buildx
else
    set -- docker buildx
fi
build_local_api "$@"
compose up -d --wait --wait-timeout 180 web
echo "Chrono App http://localhost:$SITE_PORT/zh/"
if [ "$action" = check ]; then
    sh infra/local/login.sh
    sh infra/local/accept.sh
fi
