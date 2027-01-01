#!/bin/sh
# Sourced by cluster.sh after checking the isolated Compose project.
guild_storage() {
    mkdir -p "$guild/mongo" "$guild/valkey"
    for file in mongo/root mongo/password valkey/password; do
        openssl rand -hex 32 >"$guild/$file"
    done
    openssl rand -base64 48 >"$guild/mongo/key"
    openssl rand -base64 32 >"$guild/master"
    (
        cd "$guild/valkey" || exit
        openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes -days 30 \
            -subj /CN=orbit-local-valkey -keyout ../ca.key -out ca.crt
        openssl req -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes -subj /CN=guild-valkey \
            -keyout server.key -out ../server.csr
        printf 'subjectAltName=DNS:guild-valkey\nextendedKeyUsage=serverAuth\n' >../extensions
        openssl x509 -req -in ../server.csr -CA ca.crt -CAkey ../ca.key -CAcreateserial \
            -extfile ../extensions -days 30 -out server.crt
        chmod 644 ca.crt server.crt
        cat >valkey.conf <<EOF
port 0
tls-port 6379
tls-cert-file /tmp/server.crt
tls-key-file /tmp/server.key
tls-ca-cert-file /tmp/ca.crt
tls-auth-clients no
maxmemory-policy volatile-lru
user default off
user guild on >$(cat password) ~* &* +@all
EOF
    )
}

guild_settings() {
    jq -ner --arg browser "${1:-}" --slurpfile service "$clients/guild-service.json" \
        --slurpfile intro "$clients/guild-intro.json" --slurpfile board "$clients/guild-board.json" \
        --slurpfile runner "$clients/guild-runner.json" \
        --rawfile mongo "$guild/mongo/password" --rawfile master "$guild/master" \
        --rawfile valkey "$guild/valkey/password" '
        (if $browser=="" then "" else ","+($browser|select(test("^[a-zA-Z0-9_.~-]+$"))) end) as $extra |
        [$service[0].id, $intro[0].id, $intro[0].client_secret, $board[0].id, $runner[0].id] |
        select(all(.[]; type == "string" and test("^[a-zA-Z0-9_.~-]+$"))) |
        "GUILD_NYXID_SERVICE_ID=\(.[0])",
        "GUILD_NYXID_ASSERTION_AUDIENCE=guild-local",
        "GUILD_NYXID_CLIENT_ID=\(.[1])",
        "GUILD_NYXID_CLIENT_SECRET=\(.[2])",
        "GUILD_NYXID_CLIENTS=\(.[3]),\(.[4])\($extra)",
        "GUILD_NYXID_PEOPLE_CLIENTS=\(.[3])\($extra)",
        "GUILD_BOARD_CLIENT_ID=\(.[3])",
        "GUILD_MONGODB_URL=mongodb://guild:\($mongo|rtrimstr("\n"))@guild-mongo:27017/guild?replicaSet=guild",
        "GUILD_MASTER_KEYS=1:\($master|rtrimstr("\n"))",
        "GUILD_VALKEY_PASSWORD=\($valkey|rtrimstr("\n"))"
    ' >"$guild/service.new"
    mv "$guild/service.new" "$guild/service.env"
}

guild_health() {
    curl -q --noproxy '*' -fsS --max-time 15 -D "$guild/headers" "$board_url/readyz" >"$guild/ready"
    cat "$guild/ready"
    jq -e '.status == "ready" and .version == "1.0.0"' "$guild/ready" >/dev/null
    grep -i '^x-guild-version:.*e9af3b3cdb0a13f0f712f9ae825063ab39544f9d' "$guild/headers"
    code=$(curl -q --noproxy '*' -sS --max-time 10 -o /dev/null -w '%{http_code}' "$board_url/v1/me")
    [ "$code" = 401 ] || { echo "Unauthenticated Guild returned $code" >&2; return 1; }
    echo "Guild $board_url anonymous /v1/me HTTP $code"
}

guild_directory_ready() (
    # /readyz can precede the first directory confirmation. The service emits
    # this one notification after reading the stored NyxID confirmation.
    container=$(compose --profile guild ps -q guild)
    [ -n "$container" ] || exit 1
    started=$(docker inspect -f '{{.State.StartedAt}}' "$container")
    mkfifo "$work/directory"
    timeout 95 docker logs --since "$started" -f "$container" >"$work/directory" 2>&1 &
    watch_pid=$!
    trap 'kill "$watch_pid" 2>/dev/null || :; wait "$watch_pid" || :' EXIT
    while IFS= read -r entry; do
        case $entry in
            *'"message":"organization workspaces follow NyxID"'*) echo 'Guild directory confirmed'; exit 0 ;;
        esac
    done <"$work/directory"
    echo 'Guild has not confirmed NyxID organization access' >&2
    exit 1
)

guild_http() { curl -q --noproxy '*' "$@"; }

guild_runner_version() {
    gr=${GUILD_RUNNER:?set the path to the verified Guild Runner}
    [ "$("$gr" --version)" = 'guild-runner 1.0.0 e9af3b3cdb0a13f0f712f9ae825063ab39544f9d' ] ||
        { echo 'Unexpected Guild Runner version' >&2; return 2; }
}

guild_configure() {
    browser=
    case ${APP_DEV_GUILD_PEOPLE:-board} in
        board) ;;
        orbit)
            browser=$(guild_browser_client "$1/api/auth/nyxid/callback") || return
            [ -n "$browser" ] || return 2 ;;
        *) echo 'Expected board or orbit for APP_DEV_GUILD_PEOPLE' >&2; return 2 ;;
    esac
    if [ ! -f "$clients/guild-identity.json" ]; then guild_clients "$browser"; fi
    if [ -n "$browser" ]; then guild_service_client "$browser" || return; fi
    guild_settings "$browser"
}

guild_action() {
    set +x
    . infra/local/consent.sh
    . infra/local/guild-identity.sh
    . infra/local/guild-order.sh
    request() { curl -q --globoff --noproxy '*' --max-time 20 -fsS "$@"; }
    guild=$APP_DEV_STATE/guild
    clients=$APP_DEV_STATE/joint
    nyx=http://localhost:$NYX_PORT
    consent_origin=http://localhost:$NYX_WEB_PORT
    board_url=http://localhost:$GUILD_PORT
    service_url=http://localhost:8080
    runner_url=$board_url
    runner_login=$nyx
    case $1 in
        guild-connect|guild-runner)
            guild_runner_version
            if [ "$1" = guild-runner ]; then exec "$gr" --settings "$guild/runner.toml"; fi ;;
    esac
    work=$(mktemp -d "$APP_DEV_STATE/guild-work.XXXXXX")
    trap 'rm -r "$work"' EXIT
    trap 'exit 130' HUP INT TERM
    case $1 in
        guild-up)
            if [ ! -d "$guild" ]; then guild_storage; fi
            guild_configure "http://localhost:$SITE_PORT"
            compose --profile guild up -d --wait --wait-timeout 150 guild
            guild_directory_ready
            guild_health ;;
        guild-check) guild_health ;;
        guild-connect) guild_health; guild_connect ;;
        guild-recovery)
            guild_health
            . infra/local/guild-recovery.sh
            guild_recovery ;;
        guild-order|guild-result|guild-offline) guild_order "$1" ;;
    esac
}
