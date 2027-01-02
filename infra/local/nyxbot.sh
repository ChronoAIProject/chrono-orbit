#!/bin/sh
# Invoked under the isolated app-dev lock. Only model-up can read the host key.
set -eu
set +x
umask 077

fail_model() { echo "$1" >&2; exit 2; }

model_provider() {
    # Only accept the named provider in the top-level Codex configuration.
    # A profile override, missing section or non-matching origin cannot redirect the key.
    awk -F '"' -v allowed="$base_url" '
        /^\[/ { section=$1 }
        !section && /^model_provider *= *"[a-zA-Z0-9_-]+" *$/ { name=$2; count++ }
        section=="[model_providers." name "]" && /^base_url *= *"[^"]+" *$/ {
            if ($2==allowed) matches++
            urls++
        }
        END { exit !(name && count==1 && urls==1 && matches==1) }
    ' "$HOME/.codex/config.toml" || fail_model 'Expected the approved Codex provider URL'
}

model_policy() {
    # The packaged defaults can be root-readable. Do not elevate the worker.
    docker cp "$id:/app/config/policy.json" - | tar -xOf - |
        jq -ces --arg base "$base_url" --arg model "$model" --arg effort "$effort" '
            select(length==1) | .[0] | .profiles={chat:{source:"direct",model:$model,
                baseUrl:$base,credentialEnv:"PLATFORM_MODEL_API_KEY",reasoningEffort:$effort,
                webSearch:false,imageInput:false}} | .defaultProfile="chat" | .maxTurnSeconds=180 | .maxToolCalls=1'
}

model_identity() {
    docker inspect --type container "$id" | jq -er --arg id "$id" --arg image "$image" \
        --arg net "container:$network" --arg action "$boot" --arg port "$port" \
        --arg url "http://localhost:$NYX_PORT" --arg slug "$slug" '
        select(length==1) | .[0] |
        select(.Id==$id and .Image==$image and .HostConfig.NetworkMode==$net
            and .HostConfig.CapDrop==["ALL"] and .HostConfig.SecurityOpt==["no-new-privileges"]
            and (.HostConfig.Tmpfs["/tmp"]|type=="string") and .Mounts==[]
            and .Config.User=="10001:10001" and .Config.Entrypoint==["/usr/bin/tini"]
            and .Config.Cmd==["--","/bin/sh","-ec",$action]
            and ((["ENVIRONMENT=development","STORAGE_BACKEND=memory","POLICY_FILE=/tmp/policy.json",
                "NYXID_BASE_URL="+$url,"NYXAGENT_SERVICE_SLUG="+$slug,"PORT="+$port] - .Config.Env)==[]))
        | .State.Status'
}

model_wait() (
    # One native log stream. Never poll readiness or print service traffic.
    started=$(docker inspect --format '{{.State.StartedAt}}' "$id") || exit 2
    dir=$(mktemp -d "$APP_DEV_STATE/ready.XXXXXXXX") || exit 2
    mkfifo "$dir/started" || exit 2
    timeout 60 docker logs --since "$started" --follow "$id" >"$dir/started" 2>&1 &
    watch_pid=$!
    trap 'kill "$watch_pid" 2>/dev/null || :; wait "$watch_pid" || :; rm -f "$dir/started"; rmdir "$dir"' EXIT
    jq -ne 'first(inputs | select(.target=="nyxagent" and .fields.message=="NyxAgent ready"))' \
        <"$dir/started" >/dev/null
)

model_inject() {
    policy=$(model_policy) || fail_model 'Cannot load the image policy'
    printf '%s\n' "$policy" | docker exec -i "$id" sh -ec 'test -p /tmp/init; umask 077; cat >/tmp/policy.json'
    # The existing local auth file is the only persistent copy. Do not use docker -e.
    # The three variables expand inside the container only.
    # shellcheck disable=SC2016
    {
        openssl rand -base64 32 && openssl rand -base64 32 &&
        jq -ers 'select(length==1) | .[0].OPENAI_API_KEY |
            select(type=="string" and test("\\A[!-~]{15,}\\z"))' "$HOME/.codex/auth.json"
    } | timeout 15 docker exec -i "$id" sh -ec '
        IFS= read -r a && IFS= read -r b && IFS= read -r key || exit 2
        test -p /tmp/init
        printf "%s\n" "$a" "$b" "$key" >/tmp/init' || fail_model 'Missing key or interrupted model initialization'
    model_wait || fail_model 'Model startup unconfirmed. Keep the original container and check its logs.'
}

model_service() {
    : "${APP_DEV_STATE:?}" "${APP_DEV_PORT_BASE:?}" "${COMPOSE_PROJECT_NAME:?}" "${NYX_PORT:?}"
    context=$(docker context show)
    case $(docker context inspect "$context" --format '{{.Endpoints.docker.Host}}') in
        unix:///*) [ -z "${DOCKER_HOST:-}" ] || fail_model 'Unexpected Docker host override' ;;
        *) fail_model 'Only a dedicated local Docker socket is supported' ;;
    esac
    config=$APP_DEV_STATE/nyxbot.json
    receipt=$APP_DEV_STATE/nyxbot.id
    cfg=$(jq -ces 'select(length==1)|.[0]|select(keys==["baseUrl","image","model","port","reasoningEffort","slug"]
        and (.reasoningEffort|IN("low","medium","high"))
        and (.image|test("\\Asha256:[0-9a-f]{64}\\z"))
        and (.baseUrl|test("\\Ahttps://[a-zA-Z0-9.-]+(/[A-Za-z0-9._/-]*)?\\z"))
        and (.model|test("\\A[a-zA-Z0-9._-]+\\z")) and (.slug|test("\\A[a-z0-9_-]+\\z"))
        and (.port|type=="number" and floor==. and .>=1024 and .<=65535))' "$config") ||
        fail_model 'Invalid local model configuration'
    image=$(printf '%s' "$cfg" | jq -r .image)
    port=$(printf '%s' "$cfg" | jq -r .port)
    slug=$(printf '%s' "$cfg" | jq -r .slug)
    base_url=$(printf '%s' "$cfg" | jq -r .baseUrl)
    model=$(printf '%s' "$cfg" | jq -r .model)
    effort=$(printf '%s' "$cfg" | jq -r .reasoningEffort)
    network=$(docker inspect --type container "$COMPOSE_PROJECT_NAME-nyxid-1" |
        jq -er --arg owner "$COMPOSE_PROJECT_NAME" 'select(length==1)|.[0]|
            select(.Config.Labels["com.docker.compose.project"]==$owner and
                .Config.Labels["com.docker.compose.service"]=="nyxid")|.Id')
    boot='
umask 077
mkfifo /tmp/init
{ IFS= read -r SESSION_ENCRYPTION_KEY; IFS= read -r SESSION_BINDING_KEY; IFS= read -r PLATFORM_MODEL_API_KEY; } </tmp/init
rm /tmp/init
export SESSION_ENCRYPTION_KEY SESSION_BINDING_KEY PLATFORM_MODEL_API_KEY
exec /usr/local/bin/nyxagent'
    if [ -e "$receipt" ]; then
        id=$(cat "$receipt")
    else
        [ "$1" = model-up ] || fail_model 'No local model receipt'
        model_provider
        id=$(docker create --pull never --name "orbit-nyxagent-$APP_DEV_PORT_BASE" \
            --network "container:$network" --cap-drop ALL --security-opt no-new-privileges \
            --tmpfs /tmp:mode=1777,size=256m --entrypoint /usr/bin/tini \
            -e ENVIRONMENT=development -e STORAGE_BACKEND=memory -e POLICY_FILE=/tmp/policy.json \
            -e NYXID_BASE_URL="http://localhost:$NYX_PORT" -e NYXAGENT_SERVICE_SLUG="$slug" \
            -e PORT="$port" "$image" -- /bin/sh -ec "$boot")
        printf '%s\n' "$id" >"$receipt"
    fi
    case $id in ''|*[!a-f0-9]*) fail_model 'Invalid model receipt' ;; esac
    [ "${#id}" = 64 ] || fail_model 'Expected the original full model ID'
    state=$(model_identity) || fail_model 'Unexpected model container, image or project'
    case "$1:$state" in
        model-down:running|model-down:exited|model-down:created)
            if [ "$state" = running ]; then docker stop -t 60 "$id"; fi
            docker rm "$id"
            rm "$receipt"
            return ;;
        model-up:created|model-up:exited)
            model_provider
            docker start "$id" >/dev/null
            model_inject ;;
        model-up:running)
            if docker exec "$id" test -p /tmp/init; then
                model_provider
                model_inject
            fi ;;
        model-check:running)
            if docker exec "$id" test -p /tmp/init; then
                fail_model 'Model is waiting for local credentials. Run app-dev model-up.'
            fi ;;
        *) fail_model 'Local model is not ready' ;;
    esac
    expected=$(model_policy)
    docker exec "$id" cat /tmp/policy.json | jq -es --argjson expected "$expected" \
        'length==1 and .[0]==$expected' >/dev/null || fail_model 'Active model policy differs'
    docker exec "$network" curl -q --noproxy '*' -fsS --max-time 5 "http://127.0.0.1:$port/readyz" |
        jq -es 'length==1 and .[0].status=="ready"' >/dev/null || fail_model 'Model service not ready'
    echo "Local model ready ($model, $effort). No model request was sent."
}

model_service "$@"
