#!/bin/sh
# API and Vite keep their internal ports. NyxID's issuer must match inside and outside.
compose_ports() {
    case ${APP_DEV_PORT_BASE:-} in
        '')
            NYX_WEB_PORT=3000 API_A_PORT=3001 API_B_PORT=3002 API_C_PORT=3003
            SITE_PORT=5173 NYX_PORT=13921 GUILD_PORT=0 ;;
        *[!0-9]*|0*|??????*) echo 'Invalid APP_DEV_PORT_BASE' >&2; return 2 ;;
        *)
            base=$APP_DEV_PORT_BASE
            if [ "$base" -lt 1024 ] || [ "$base" -gt 65529 ]; then
                echo 'APP_DEV_PORT_BASE needs seven unprivileged ports' >&2
                return 2
            fi
            NYX_WEB_PORT=$base API_A_PORT=$((base+1)) API_B_PORT=$((base+2))
            API_C_PORT=$((base+3)) SITE_PORT=$((base+4)) NYX_PORT=$((base+5))
            GUILD_PORT=$((base+6)) ;;
    esac
    case $NYX_PORT in
        3001|3002|3003|5173|8080|9090|13922)
            echo 'NyxID would collide with another listener inside the project' >&2; return 2 ;;
    esac
    export NYX_WEB_PORT API_A_PORT API_B_PORT API_C_PORT SITE_PORT NYX_PORT GUILD_PORT
}

check_compose_target() {
    server=$(docker info --format '{{.ID}}') || return
    [ -n "$server" ] || return 2
    if [ -f "$APP_DEV_STATE/server" ]; then
        [ "$(cat "$APP_DEV_STATE/server")" = "$server" ] || {
            echo 'This port range belongs to a different Docker engine' >&2
            return 2
        }
    else
        case $1 in
            up|identity|check) ;;
            *) echo 'No owned Compose project' >&2; return 2 ;;
        esac
        for resource in container volume network; do
            existing=$(docker "$resource" ls -q --filter "label=com.docker.compose.project=$COMPOSE_PROJECT_NAME") || return
            [ -z "$existing" ] || { echo "Unowned Compose $resource" >&2; return 2; }
        done
        printf '%s\n' "$server" >"$APP_DEV_STATE/server"
    fi
    case $1 in down|purge) return 0 ;; esac
    command -v lsof >/dev/null || { echo 'lsof required to check host ports' >&2; return 2; }
    for port in "$NYX_WEB_PORT" "$API_A_PORT" "$API_B_PORT" "$API_C_PORT" "$SITE_PORT" "$NYX_PORT" "$GUILD_PORT"; do
        if lsof -nP -iTCP:"$port" -sTCP:LISTEN >/dev/null; then
            owned=$(docker ps -q --filter "label=com.docker.compose.project=$COMPOSE_PROJECT_NAME" --filter "publish=$port")
            [ -n "$owned" ] || { echo "Local port $port is already in use" >&2; return 2; }
        fi
    done
}
