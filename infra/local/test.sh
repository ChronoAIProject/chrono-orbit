#!/bin/sh
set -eu
(
    . infra/local/capacity-metrics.sh
    sleep() { [ "$1" = 2 ] || return 99; paused=yes; }
    paused=no
    sample_interval unpaced
    pace_round 2
    [ "$paused" = no ]
    sample_interval paced
    pace_round 1
    [ "$paused" = no ]
    pace_round 2
    [ "$paused" = yes ]
    if sample_interval other; then exit 1; else [ "$?" = 2 ]; fi
    if quantiles || quantiles 9 8 || quantiles 1 unknown; then exit 1; fi
    [ "$(quantiles 1001)" = '1 2 2 2' ]
    set --
    i=1
    while [ "$i" -le 100 ]; do set -- "$@" "$((i*1000))"; i=$((i+1)); done
    [ "$(quantiles "$@")" = '100 50 95 99' ]
    [ "$(quantiles 1 1001 2001)" = '3 2 3 3' ]
    budget_sequence 2 2 <<'EOF'
2 sample-1 2 2
3 sample-2 2 4
EOF
    for last in '' '3 sample-1 2 4' '3 sample-2 1 4' '4 sample-2 2 4' '3 sample-2 2 2'; do
        if printf '2 sample-1 2 2\n%s\n' "$last" | budget_sequence 2 2; then exit 1; fi
    done
    sample_verdict 2 2 0 0
    if sample_verdict 2 1 0 0; then exit 1; else [ "$?" = 2 ]; fi
    if sample_verdict 2 2 1 0; then exit 1; else [ "$?" = 1 ]; fi
    if sample_verdict 2 2 0 1; then exit 1; else [ "$?" = 2 ]; fi
    client=isolated site=http://localhost:4004 tenant=a slot=1 samples=/dev/null
    curl() {
        [ "$*" = '-q --noproxy * --globoff -sS --max-time 8 -H @isolated/browser.header -H Origin: http://localhost:4004 -H Content-Type: application/json -o isolated/reply -w %{http_code} %{time_total} http://localhost:4001/budget --data-binary @input' ] || return 97
        echo "$timed_response"
        return "$rc"
    }
    timed_response='200 0.012345' rc=0
    url=http://localhost:4001
    timed_request write http://localhost:4001/budget --data-binary @input
    [ "$url" = http://localhost:4001 ]
    timed_response='429 0.005000'
    if timed_request write http://localhost:4001/budget --data-binary @input; then exit 1; else [ "$?" = 1 ]; fi
    timed_response='200 8.000000' rc=28
    if timed_request write http://localhost:4001/budget --data-binary @input; then exit 1; else [ "$?" = 2 ]; fi
    echo 'Capacity quantiles, transport, missing and duplicate receipt checks passed.'
)
(
    . infra/local/restore-guild.sh
    . infra/local/restore-ledger.sh
    clock_gate 0 0
    clock_gate 300 3600
    for times in '301 1' '1 3601' '-1 1' '1 -1'; do
        if clock_gate "${times% *}" "${times#* }"; then exit 1; fi
    done
    fixture_status DELETE 204
    if fixture_status DELETE 200 || fixture_status POST 204; then exit 1; fi
    mock_package amd64
    [ "$package" = guild-mock-v1.0.0-linux-x86_64 ]
    mock_package arm64
    [ "$package" = guild-mock-v1.0.0-linux-arm64 ]
    if mock_package unknown 2>/dev/null; then exit 1; fi
    docker() {
        case "$*" in
            'inspect --format {{.Id}} orbit.restore={{index .Config.Labels "orbit.restore"}} {{.HostConfig.NetworkMode}} unique')
                echo "$identity"
                return "$inspect_rc" ;;
            'stop -t 5 unique') actions="${actions}stop"; return "$stop_rc" ;;
            'rm -v unique') actions="${actions}remove" ;;
            *) return 99 ;;
        esac
    }
    inspect_rc=0 stop_rc=0
    for identity in 'other orbit.restore=A none' 'unique orbit.restore=B none' 'unique orbit.restore=A bridge'; do
        actions=''
        if retire_database unique orbit.restore=A; then exit 1; fi
        [ -z "$actions" ]
    done
    identity='unique orbit.restore=A none'
    inspect_rc=124
    if retire_database unique orbit.restore=A; then exit 1; fi
    [ -z "$actions" ]
    inspect_rc=0 stop_rc=1
    if retire_database unique orbit.restore=A; then exit 1; fi
    [ "$actions" = stop ]
    stop_rc=0 actions=''
    retire_database unique orbit.restore=A
    [ "$actions" = stopremove ]
    node=unique
    guild_image=production
    docker() {
        case "$*" in
            'run --rm -i --pull never --platform linux/amd64 --network container:unique --memory 384m --memory-swap 384m --cpus 1 --cap-drop ALL --read-only -e GUILD_MONGODB_URL -e GUILD_MONGODB_DATABASE -e GUILD_MASTER_KEYS production erasures apply')
                IFS= read -r input
                [ "$input" = partial ] || return 97
                echo 'the list does not end with the number of its erasures' >&2
                return "$rc" ;;
            *) return 98 ;;
        esac
    }
    for rc in 1 124; do
        status=0
        actual=$(printf '%s\n' partial | guild_tool erasures apply 2>&1) || status=$?
        [ "$status" = "$rc" ] && [ "$actual" = 'the list does not end with the number of its erasures' ] || exit 1
    done
    echo 'Restore clock boundaries, Guild input, refusal and timeout checks passed.'
)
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

# Exercise the production path without a daemon or a compiler.
. infra/local/build-api.sh
(
    APP_DEV_STATE=$(mktemp -d)
    trap 'rm -rf -- "$APP_DEV_STATE"' EXIT
    APP_DEV_SOURCE=/input
    COMPOSE_PROJECT_NAME=owned
    APP_DEV_BUILD_CONTEXT=
    compose() {
        [ "$*" = 'exec -T mongo df -Pk /data/db' ] || return 99
        printf 'header\ndev 5000000 300000 %s 10%% /data/db\n' "$space"
        return "$probe"
    }
    docker() {
        case "$*" in
            'context inspect compile --format {{.Endpoints.docker.Host}}') echo "$socket" ;;
            'info --format {{.ID}} {{.Architecture}}') echo 'live aarch64' ;;
            '--context compile info --format {{.ID}} {{.Architecture}}') echo "$engine" ;;
            'image load')
                [ "$(cat)" = image ] || return 98
                echo loaded
                return "$import_rc" ;;
            *) return 99 ;;
        esac
    }
    # Passed by name to build_local_api.
    # shellcheck disable=SC2329
    compiler() {
        case "$*" in
            "build --load -f $PWD/infra/local/api.Dockerfile -t owned-api:dev /input") echo local ;;
            "build --builder compile --output type=docker,dest=-,compression=uncompressed,force-compression=true -f $PWD/infra/local/api.Dockerfile -t owned-api:dev /input")
                [ "$DOCKER_CONTEXT" = compile ] || return 99
                echo image ;;
            *) return 99 ;;
        esac
        return "$build_rc"
    }
    check_build() {
        rc=0
        result=$(build_local_api compiler 2>"$APP_DEV_STATE/log") || rc=$?
        [ "$rc:$result" = "$1" ] || { cat "$APP_DEV_STATE/log" >&2; echo "unexpected build $rc:$result" >&2; exit 1; }
        set -- "$APP_DEV_STATE"/image.*
        [ ! -e "$1" ]
    }
    probe=0 build_rc=0 import_rc=0 space=4194304
    check_build 0:local
    space=4194303
    check_build 2:
    space=unknown
    check_build 2:
    space=4194304 probe=124
    check_build 124:
    probe=0 space=2800000 APP_DEV_BUILD_CONTEXT=compile
    socket=tcp://example.invalid engine='build aarch64'
    check_build 2:
    socket=unix:///compile engine='live aarch64'
    check_build 2:
    engine='build x86_64'
    check_build 2:
    engine='build aarch64' build_rc=17
    check_build 17:
    build_rc=0 space=2
    check_build 2:
    space=2800000 import_rc=15
    check_build 15:loaded
    import_rc=0
    check_build 0:loaded
    echo 'Local build space, separate engine, failed build, import and cleanup checks passed.'
)
(
    APP_DEV_STATE=$(mktemp -d)
    trap 'rm -rf -- "$APP_DEV_STATE"' EXIT
    APP_DEV_SOURCE="$APP_DEV_STATE/build-fixed"
    compose() {
        [ "$*" = "config --no-env-resolution --format json web" ] || return 99
        echo '{"services":{"web":{"image":"pinned-web"}}}'
    }
    git() {
        [ "$*" = 'archive --format=tar fixed -- web docs locales.json' ] || return 99
        echo fixed-tree
        return "$archive_rc"
    }
    docker() {
        [ "$*" = "run --rm -i --network none -v $APP_DEV_SOURCE:/candidate --entrypoint /bin/sh pinned-web -ec $stage_web" ] || return 99
        [ "$(cat)" = fixed-tree ] || return 99
        echo delivered
        return "$engine_rc"
    }
    for case_id in archive offline ok; do
        archive_rc=0 engine_rc=0 rc=0
        case $case_id in
            archive) archive_rc=17; expect=17: ;;
            offline) engine_rc=125; expect=125:delivered ;;
            ok) expect=0:delivered ;;
        esac
        result=$(stage_fixed_web fixed) || rc=$?
        [ "$rc:$result" = "$expect" ] || { echo "unexpected staging $rc:$result" >&2; exit 1; }
        set -- "$APP_DEV_STATE"/web-archive.*
        [ ! -e "$1" ]
    done
    echo 'Web input scope, staging failure and archive cleanup checks passed.'
)

guild=/mock
board_url=http://localhost:65535
work=/mock
curl() {
    case "$*" in
        "-q --noproxy * -sS --max-time 20 -b /mock/cookie -H Origin: http://localhost:65535 -H Idempotency-Key: orbit-local-first -H Content-Type: application/json -X POST http://localhost:65535/v1/orders -w %{http_code} -o /mock/body --data-binary @/mock/input")
            printf %s "$order_response"; return "$order_transport" ;;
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
    order_response=${pair%:*}
    order_transport=${pair#*:}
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

# A missing reply is not evidence of fencing. The second delivery uses the
# first delivery's key and bytes, even though its receipt has a different name.
(
    . infra/local/guild-recovery.sh
    root=workspaces/ws
    receipts=/mock/recovery
    jq() {
        case "$*" in
            '-er .run.holder.id /mock/recovery/second.json') echo worker ;;
            '-er .run.fence /mock/recovery/second.json') echo 2 ;;
            '-er .run.id /mock/recovery/second.json') echo run2 ;;
            *) return 99 ;;
        esac
    }
    guild_exchange() {
        case "$*" in
            'POST orbit-lease-submit-second workspaces/ws/runs/run2/submit -H Acting-As: worker -H Fencing-Token: 2 --data-binary @/mock/recovery/second-result.json')
                printf %s "$response"; return "$recovery_transport" ;;
            *) return 99 ;;
        esac
    }
    mv() {
        [ "$1" = /mock/body ] && [ "$2" = "$receipts/$name.json" ] || return 99
        saved=yes
    }
    for name in accepted replay; do
        recovery_transport=0 response=200 saved=no
        recovery_submit second "$name" 200 >/dev/null
        [ "$saved" = yes ]
    done
    name=denied
    for pair in 409:0 200:0 503:0 000:28; do
        response=${pair%:*}
        recovery_transport=${pair#*:}
        saved=no rc=0
        recovery_submit second "$name" 409 >/dev/null || rc=$?
        case $pair in
            409:0) [ "$rc:$saved" = 0:yes ] ;;
            000:28) [ "$rc:$saved" = 28:no ] ;;
            *) [ "$rc:$saved" = 1:yes ] ;;
        esac
    done
    if printf ': keep-alive\n\n' | next_offer; then exit 1; fi
    [ "$(printf 'id: 5\ndata:one\n\ndata:two\n' | next_offer)" = one ]
    item=ticket cursor=7 old=worker
    cat() { [ "$1" = "$receipts/stream.err" ] || exit 99; }
    jq() {
        case "$*" in
            "-e --arg item ticket --arg after 7 --arg old worker "*" /mock/recovery/reoffered.json")
                return "$validation" ;;
            *) exit 99 ;;
        esac
    }
    validation=0
    recovery_offer 0 0
    recovery_offer 23 0
    if recovery_offer 23 1 || recovery_offer 28 0 || recovery_offer 0 1; then exit 1; fi
    validation=1
    if recovery_offer 23 0; then exit 1; fi
    echo 'Fenced submit, replay, denial and interrupted stream checks passed.'
)

# A concurrent attempt may have just reserved this directory. Its progress
# is unknown. Do not log in, register another worker or issue a new order.
(
    . infra/local/guild-recovery.sh
    clients=/mock
    jq() { echo ws; }
    mkdir() { [ "$1" = /mock/recovery ] || exit 99; return 73; }
    guild_board() { exit 99; }
    guild_exchange() { exit 99; }
    rc=0
    guild_recovery >/dev/null || rc=$?
    [ "$rc" = 73 ]
    echo 'Concurrent recovery stops before any Guild request.'
)

# A failed browser-client lookup must not change the existing Guild settings.
(
    guild_browser_client() {
        [ "$1" = "$expected_callback" ] || return 98
        printf '%s' "$candidate"
        return "$lookup"
    }
    guild_clients() { registered=${1:-board}; }
    guild_service_client() {
        [ "$1" = interactive ] || return 97
        return "$registration"
    }
    guild_settings() { selected=${1:-board}; }
    clients=/mock
    unset APP_DEV_GUILD_PEOPLE
    guild_configure "http://localhost:$SITE_PORT"
    [ "$registered:$selected" = board:board ]
    APP_DEV_GUILD_PEOPLE=orbit
    expected_callback=https://app.test:28443/api/auth/nyxid/callback
    selected=unchanged
    lookup=28
    candidate=partial
    rc=0
    guild_configure https://app.test:28443 || rc=$?
    [ "$rc:$registered:$selected" = 28:board:unchanged ]
    lookup=0
    candidate=
    if guild_configure https://app.test:28443; then exit 1; fi
    [ "$selected" = unchanged ]
    candidate=interactive
    registration=1
    if guild_configure https://app.test:28443; then exit 1; fi
    [ "$registered:$selected" = interactive:unchanged ]
    registration=0
    guild_configure https://app.test:28443
    [ "$selected" = interactive ]
    expected_callback="http://localhost:$SITE_PORT/api/auth/nyxid/callback"
    selected=unchanged
    guild_configure "http://localhost:$SITE_PORT"
    [ "$selected" = interactive ]
    APP_DEV_GUILD_PEOPLE=runner
    if guild_configure https://app.test:28443 2>/dev/null; then exit 1; fi
    [ "$selected" = interactive ]
    echo 'Board default, interactive opt-in and client rejection checks passed.'
)
# A model service may only be initialized in its original local project.
# All Docker, timeout and random generator calls below are command doubles.
(
    unset DOCKER_HOST
    model_temp=$(mktemp -d)
    trap 'rm -rf "$model_temp"' EXIT
    APP_DEV_STATE=$model_temp
    HOME=$model_temp
    APP_DEV_PORT_BASE=30000
    NYX_PORT=30005
    COMPOSE_PROJECT_NAME=owned
    mkdir "$HOME/.codex"
    printf '%s\n' 'model_provider = "selected"' '[model_providers.selected]' 'base_url = "https://model.test/"' >"$HOME/.codex/config.toml"
    mock_id=$(printf '%064d' 1)
    printf '%s\n' "$mock_id" >"$model_temp/nyxbot.id"
    jq -n --arg image "sha256:$mock_id" '{model:"example",reasoningEffort:"high",baseUrl:"https://model.test/",image:$image,slug:"demo",port:8495}' >"$model_temp/nyxbot.json"
    # Never pass even the synthetic credential as a CLI argument or log line.
    key_fixture=only-for-initialization
    docker() {
        case "$*" in *"$key_fixture"*) echo leaked >"$model_temp/leak"; exit 99 ;; esac
        case "$*" in
            'context show') echo testing ;;
            'context inspect testing --format {{.Endpoints.docker.Host}}') echo "$endpoint" ;;
            'inspect --type container owned-nyxid-1')
                echo '[{"Id":"local","Config":{"Labels":{"com.docker.compose.project":"owned","com.docker.compose.service":"nyxid"}}}]' ;;
            "inspect --type container $mock_id")
                jq -n --arg id "$mock_id" --arg image "$pinned" --arg boot "$boot" '
                    [{Id:$id,Image:$image,Mounts:[],State:{Status:"running"},
                      HostConfig:{NetworkMode:"container:local",Tmpfs:{"/tmp":"mode=1777"},CapDrop:["ALL"],SecurityOpt:["no-new-privileges"]},
                      Config:{User:"10001:10001",Entrypoint:["/usr/bin/tini"],Cmd:["--","/bin/sh","-ec",$boot],
                        Env:["PORT=8495","NYXID_BASE_URL=http://localhost:30005","NYXAGENT_SERVICE_SLUG=demo",
                            "POLICY_FILE=/tmp/policy.json","ENVIRONMENT=development","STORAGE_BACKEND=memory"]}}]' ;;
            "exec $mock_id test -p /tmp/init") test "$phase" = waiting ;;
            "cp $mock_id:/app/config/policy.json -") echo '{}' ;;
            "exec -i $mock_id sh -ec test -p /tmp/init; umask 077; cat >/tmp/policy.json") cat >"$model_temp/policy" ;;
            "exec $mock_id cat /tmp/policy.json") cat "$model_temp/policy" ;;
            "inspect --format {{.State.StartedAt}} $mock_id") echo now ;;
            "exec local curl -q --noproxy * -fsS --max-time 5 http://127.0.0.1:8495/readyz") echo "$readiness" ;;
            *) echo unexpected >"$model_temp/unexpected"; exit 99 ;;
        esac
    }
    tar() { [ "$*" = '-xOf -' ] && cat; }
    openssl() { [ "$*" = 'rand -base64 32' ] && echo ephemeral; }
    timeout() {
        case "$*" in
            "15 docker exec -i $mock_id sh -ec "*)
                IFS= read -r a && IFS= read -r b && IFS= read -r secret || return 2
                [ "$a:$b:$secret" = "ephemeral:ephemeral:$key_fixture" ] || return 2
                echo accepted >>"$model_temp/inputs" ;;
            "60 docker logs --since now --follow $mock_id") echo '{"target":"nyxagent","fields":{"message":"NyxAgent ready"}}' ;;
            *) echo unexpected >"$model_temp/unexpected"; exit 99 ;;
        esac
    }
    run_model() ( . infra/local/nyxbot.sh )
    refused_model() {
        result=0
        run_model "$1" >"$model_temp/log" 2>&1 || result=$?
        [ "$result" = 2 ] && ! grep -Fq "$key_fixture" "$model_temp/log" || exit 1
        grep -Fq "$2" "$model_temp/log" || { cat "$model_temp/log" >&2; exit 1; }
    }
    phase=waiting endpoint=unix:///local pinned="sha256:$mock_id" readiness='{"status":"ready"}'
    refused_model model-check 'waiting for local credentials'
    refused_model model-up 'Missing key'
    printf '{"OPENAI_API_KEY":"%s"}\n' "$key_fixture" >"$HOME/.codex/auth.json"
    (endpoint=tcp://remote; refused_model model-up 'dedicated local Docker socket')
    (pinned=other; refused_model model-up 'Unexpected model container')
    [ ! -e "$model_temp/inputs" ]
    run_model model-up
    phase=running
    jq -e '.profiles.chat.model=="example" and .profiles.chat.reasoningEffort=="high"' "$model_temp/policy" >/dev/null
    rm "$HOME/.codex/auth.json"
    run_model model-up
    run_model model-check
    cp "$model_temp/nyxbot.json" "$model_temp/known"
    jq '.reasoningEffort="low"' "$model_temp/known" >"$model_temp/nyxbot.json"
    refused_model model-check 'Active model policy differs'
    jq '.reasoningEffort="unsupported"' "$model_temp/known" >"$model_temp/nyxbot.json"
    refused_model model-up 'Invalid local model configuration'
    cp "$model_temp/known" "$model_temp/nyxbot.json"
    (readiness='{"status":"starting"}'; refused_model model-check 'service not ready')
    echo '{}' >"$model_temp/policy"
    refused_model model-up 'Active model policy differs'
    [ "$(cat "$model_temp/inputs")" = accepted ] && [ ! -e "$model_temp/leak" ] && [ ! -e "$model_temp/unexpected" ] || exit 1
    echo 'Local model identity, secret input, readiness, reuse and failure checks passed.'
)
