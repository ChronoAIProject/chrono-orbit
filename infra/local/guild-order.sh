#!/bin/sh
guild_exchange() {
    method=$1
    key=$2
    route=$3
    shift 3
    guild_http -sS --max-time 20 -b "$guild/cookie" \
        -H "Origin: $board_url" -H "Idempotency-Key: $key" \
        -H 'Content-Type: application/json' -X "$method" "$board_url/v1/$route" \
        -w '%{http_code}' -o "$work/body" "$@"
}

guild_api() {
    method=$1
    output=$2
    route=$3
    shift 3
    code=$(guild_exchange "$method" "orbit-local-$output" "$route" "$@") || return
    printf '%s %s HTTP %s\n' "$method" "$output" "$code"
    case $code in
        200|201) mv "$work/body" "$guild/$output.json" ;;
        *) mv "$work/body" "$guild/$output.failed"; return 1 ;;
    esac
}

guild_connect() {
    if [ ! -f "$clients/org-a.json" ] || [ ! -f "$guild/state/sign-in.json" ]; then
        guild_login
        echo '{"display_name":"Orbit local a"}' >"$work/input"
        nyx_create org-a POST orgs
    fi
    guild_board
    if [ ! -f "$guild/workspace.json" ]; then
        jq '{owner:{type:"organization",id:.id},name:"Orbit local",key_prefix:"ORB",
            external_id:"orbit-local"}' "$clients/org-a.json" >"$work/input"
        guild_api POST workspace workspaces --data-binary "@$work/input"
    fi
    if [ ! -f "$guild/runtime.json" ]; then
        guild_api POST runtime runtimes --data '{"name":"Orbit local","delivery":{"type":"stream"},"external_id":"orbit-local"}'
    fi
    wid=$(jq -er --slurpfile org "$clients/org-a.json" \
        'select(.owner.type=="organization" and .owner.id==$org[0].id) | .id' "$guild/workspace.json")
    rid=$(jq -er '.runtime.id' "$guild/runtime.json")
    if [ ! -f "$guild/connection.json" ]; then
        guild_api PUT connection "workspaces/$wid/runtimes/$rid" --data '{"scopes":["agents_manage","work_perform"]}'
    fi
    jq -e --arg wid "$wid" --arg rid "$rid" '.workspace_id==$wid and .runtime_id==$rid and
        (.scopes | sort)==["agents_manage","work_perform"]' "$guild/connection.json" >/dev/null
    jq -er --arg url "$runner_url" --arg folder "$guild/state" --arg issuer "$nyx" --arg login "$runner_login" \
        --arg rid "$rid" --arg wid "$wid" --arg program "$PWD/infra/local/synthetic.sh" '
        "url = \($url|@json)",
        "folder = \($folder|@json)",
        "runtime = \($rid|@json)",
        "[nyxid]",
        "issuer = \((if $issuer==$login then $issuer else [$login,$issuer] end)|@json)",
        "client = \(.id|@json)",
        "[programs]",
        "claude = \($program|@json)",
        "[[agents]]",
        "workspace = \($wid|@json)"
    ' "$clients/guild-runner.json" >"$work/config"
    cat >>"$work/config" <<'EOF'
id = "orbit-local-arithmetic"
name = "Local arithmetic"
program = "claude"
access = "read"
personal_settings = false
EOF
    mv "$work/config" "$guild/runner.toml"
    if [ ! -f "$guild/state/sign-in.json" ]; then
        (nyx=$runner_login; runner_consent)
    fi
    "$gr" --settings "$guild/runner.toml" --check
}

guild_order() {
    # Reusing the same slot reads the original item, even past the seven-day
    # server replay window. A new slot is a deliberate new order.
    case ${GUILD_ORDER:-first} in
        first|stopped) order=${GUILD_ORDER:-first} ;;
        *) echo 'GUILD_ORDER must be first or stopped' >&2; return 2 ;;
    esac
    guild_board
    wid=$(jq -er .id "$guild/workspace.json")
    route_base=workspaces/$wid
    if [ "$1" = guild-order ] && [ ! -f "$guild/$order.json" ]; then
        guild_api GET agents "$route_base/agents"
        jq -e --slurpfile runtime "$guild/runtime.json" '
            [.items[] | select(.external_id=="orbit-local-arithmetic" and .state=="active"
                and .runtime_id==$runtime[0].runtime.id)] | select(length==1) | .[0] |
            {assignee:{type:"agent",id:.id},title:"Local arithmetic",goal:"Calculate ORBIT_LOCAL_19_PLUS_23"}
        ' "$guild/agents.json" >"$work/input" || { echo 'Start the registered Runner first' >&2; return 1; }
        guild_api POST "$order" "$route_base/work-items" --data-binary "@$work/input"
    fi
    item=$(jq -er '.id' "$guild/$order.json")
    target="$route_base/work-items/$item"
    guild_api GET "$order-final" "$target"
    guild_api GET "$order-executions" "$target/runs"
    guild_api GET "$order-trail" "$target/history"
    jq -c '{key,status,attempts,result,usage:"unknown"}' "$guild/$order-final.json"
    if [ "$1" = guild-order ]; then return; fi
    if [ "$1" = guild-offline ]; then
        jq -e --slurpfile original "$guild/$order.json" --slurpfile runs "$guild/$order-executions.json" \
            '.id==$original[0].id and .status=="queued" and .attempts==0 and $runs[0].items==[]' \
            "$guild/$order-final.json"
        return
    fi
    jq -e --slurpfile original "$guild/$order.json" --slurpfile runtime "$guild/runtime.json" \
        --slurpfile runs "$guild/$order-executions.json" --slurpfile history "$guild/$order-trail.json" '
        . as $work | .id==$original[0].id and .status=="completed" and
        .result.summary=="ORBIT_LOCAL_SUM=42" and ($runs[0].items | length==1 and
        .[0].state=="submitted" and .[0].spend_source=="unknown" and .[0].runtime_id==$runtime[0].runtime.id and
        .[0].work_item_id==$work.id and .[0].holder==$original[0].assignee and .[0].result==$work.result) and
        ([$history[0].items[].change | select(.type=="moved") | [.from,.to]] ==
            [["queued","working"],["working","completed"]])
    ' "$guild/$order-final.json"
}
