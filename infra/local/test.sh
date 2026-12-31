#!/bin/sh
set -eu
. infra/local/ports.sh
. infra/local/guild.sh
. infra/local/guild-order.sh
unset APP_DEV_PORT_BASE
compose_ports
[ "$SITE_PORT:$NYX_PORT" = 5173:13921 ]
for bad in 0 01 1023 65530 999999 a1 2996 5168 8075 9085 13917; do
    if APP_DEV_PORT_BASE=$bad compose_ports 2>/dev/null; then exit 1; fi
done
APP_DEV_PORT_BASE=65529
compose_ports
[ "$NYX_WEB_PORT:$API_A_PORT:$API_B_PORT:$API_C_PORT:$SITE_PORT:$NYX_PORT:$GUILD_PORT" = \
    65529:65530:65531:65532:65533:65534:65535 ]

# Model an occupied port in a different project. Never query a real daemon.
APP_DEV_STATE=/mock-unowned
COMPOSE_PROJECT_NAME=chrono-app-unowned
docker() {
    case "$*" in
        'info --format {{.ID}}') echo engine; return "$daemon" ;;
        'container ls -q --filter label=com.docker.compose.project=chrono-app-unowned') echo foreign ;;
        *) exit 99 ;;
    esac
}
daemon=0
result=0
check_compose_target up 2>/dev/null || result=$?
[ "$result" = 2 ]
daemon=124
result=0
check_compose_target up 2>/dev/null || result=$?
[ "$result" = 124 ]
echo 'Port, foreign project and Docker failure checks passed.'

guild=/mock
board_url=http://localhost:65535
work=/mock
curl() {
    case "$*" in
        "-q --noproxy * -sS --max-time 20 -b /mock/cookie -H Origin: http://localhost:65535 -H Idempotency-Key: orbit-local-first -H Content-Type: application/json -X POST http://localhost:65535/v1/orders -w %{http_code} -o /mock/body --data-binary @/mock/input")
            printf %s "$response"; return "$transport" ;;
        *) exit 99 ;;
    esac
}
mv() {
    case "$*" in
        '/mock/body /mock/first.json') saved=yes ;;
        '/mock/body /mock/first.failed') saved=failed ;;
        *) exit 99 ;;
    esac
}
for pair in 201:0 403:0 409:0 503:0 000:28; do
    response=${pair%:*}
    transport=${pair#*:}
    saved=no
    rc=0
    guild_api POST first orders --data-binary @/mock/input >/dev/null || rc=$?
    case $pair in
        201:0) [ "$rc:$saved" = 0:yes ] ;;
        000:28) [ "$rc:$saved" = 28:no ] ;;
        *) [ "$rc:$saved" = 1:failed ] ;;
    esac
done
echo 'Guild request, status, timeout and receipt checks passed.'
