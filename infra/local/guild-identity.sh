#!/bin/sh
# Only called through the isolated app-dev action. No user-supplied service URLs.
guild_login() {
    request -H 'Content-Type: application/json' --data-binary "@$APP_DEV_STATE/keys/account.json" \
        "$nyx/api/v1/auth/login" -o "$work/login" || return
    jq -er '.access_token | select(length>0) | "Authorization: Bearer " + .' "$work/login" >"$work/header"
}

# A lost acknowledgement must not create a second client or organization.
nyx_create() {
    receipt=$clients/$1.json
    if [ -f "$receipt" ]; then
        jq -e '.id | strings | length > 0' "$receipt" >/dev/null
        return
    fi
    [ ! -e "$receipt.pending" ] || {
        echo "Reconcile the pending NyxID request for $1 before retrying" >&2; return 2
    }
    : >"$receipt.pending"
    request -H "@$work/header" -H 'Content-Type: application/json' -X "$2" \
        --data-binary "@$work/input" "$nyx/api/v1/$3" -o "$receipt.pending"
    jq -e '.id | strings | length > 0' "$receipt.pending" >/dev/null
    mv "$receipt.pending" "$receipt"
}

guild_clients() {
    mkdir -p "$clients"
    guild_login
    for client in intro board runner; do
        jq -n --arg client "$client" --arg callback "$board_url/auth/callback" '{
            name: ("Orbit local Guild " + $client),
            client_type: (if $client == "intro" then "confidential" else "public" end),
            redirect_uris: [(if $client == "runner" then "http://127.0.0.1/callback" else $callback end)],
            allowed_scopes: (["openid","profile"] + (if $client == "runner" then ["offline_access"]
                elif $client == "board" then ["org_memberships:read"] else [] end)),
            delegation_scopes:"", broker_capability_enabled:false
        }' >"$work/input"
        nyx_create "guild-$client" POST admin/oauth-clients
        [ "$client" != runner ] || continue
        id=$(jq -er .id "$clients/guild-$client.json")
        echo '{"organization_directory_enabled":true}' >"$work/input"
        nyx_create "guild-$client-directory" PATCH "admin/oauth-clients/$id"
        jq -e --arg id "$id" '.id==$id and .organization_directory_enabled' \
            "$clients/guild-$client-directory.json" >/dev/null
    done
    jq -n --arg service "$service_url" --arg browser "$1" \
        --slurpfile intro "$clients/guild-intro.json" --slurpfile board "$clients/guild-board.json" \
        --slurpfile runner "$clients/guild-runner.json" '{
        name:"Guild local",slug:"orbit-guild-local",base_url:$service,
        service_type:"http",auth_method:"none",visibility:"private",
        developer_app_ids:[$board[0].id,$runner[0].id,($browser|select(length>0))],
        introspection_client_ids:[$intro[0].id]
    }' >"$work/input"
    nyx_create guild-service POST services
    id=$(jq -er .id "$clients/guild-service.json")
    echo '{"identity_propagation_mode":"jwt","identity_include_user_id":true,"identity_include_principal":true,
        "identity_jwt_audience":"guild-local","inject_delegation_token":false}' >"$work/input"
    nyx_create guild-identity PUT "services/$id"
    jq -e --arg id "$id" '.id==$id and .identity_include_principal and .identity_jwt_audience=="guild-local"' \
        "$clients/guild-identity.json" >/dev/null
}

# The lab operator separately checks that this version uses only the current
# person's interactive grant. Never accept a client id from the environment.
guild_browser_client() {
    guild_login || return
    request -H "@$work/header" "$nyx/api/v1/developer/oauth-clients" -o "$work/clients" || return
    jq -er --rawfile config "$APP_DEV_STATE/api.env" --arg callback "$1" '
        [$config | split("\n")[] | select(startswith("NYXID_OAUTH_CLIENT_ID=")) |
            ltrimstr("NYXID_OAUTH_CLIENT_ID=")] as $ids |
        select(($ids|length)==1) |
        [.clients[] | select(.id==$ids[0] and .is_active and .client_type=="confidential" and
            .redirect_uris==[$callback] and .allowed_scopes=="openid profile" and
            .broker_capability_enabled==false and .delegation_scopes=="")] | select(length==1) |
        .[0].id | strings | select(test("^[a-zA-Z0-9_.~-]+$"))' "$work/clients"
}

guild_service_client() {
    service_id=$(jq -er .id "$clients/guild-identity.json") || return
    request -H "@$work/header" "$nyx/api/v1/services/$service_id" -o "$work/service" || return
    jq -e --arg id "$1" --arg service "$service_id" --arg url "$service_url" \
        --slurpfile board "$clients/guild-board.json" --slurpfile runner "$clients/guild-runner.json" '
        ([$id,$board[0].id,$runner[0].id] | unique) as $apps |
        .id==$service and .base_url==$url and .visibility=="private" and .is_active and
        ($apps|length)==3 and $apps==(.developer_app_ids|sort)' "$work/service" >/dev/null
}

guild_board() {
    if [ -s "$guild/cookie" ]; then
        code=$(guild_http -sS --max-time 15 -b "$guild/cookie" -w '%{http_code}' \
            -o "$work/me" "$board_url/v1/me")
        case $code in
            200) jq -e '.person_present' "$work/me" >/dev/null; return ;;
            401) ;;
            *) echo "Guild identity HTTP $code" >&2; return 1 ;;
        esac
    fi
    guild_login
    request -c "$work/board" -w '%{redirect_url}' -o /dev/null "$board_url/auth/sign-in" >"$work/redirect"
    local_consent "$board_url/auth/callback" "$board_url/auth/callback"
    request -b "$work/board" -c "$guild/cookie" -K "$work/url" -o /dev/null
    request -b "$guild/cookie" "$board_url/v1/me" -o "$work/me"
    jq -e --slurpfile login "$work/login" '.person_present and .subject==$login[0].user_id' "$work/me" >/dev/null
}

# The official client binds an ephemeral loopback callback and reports its URL
# on stdout. Read its single notification, then wait for the original process.
runner_consent() (
    mkfifo "$work/output"
    SSH_CONNECTION=local "$gr" --settings "$guild/runner.toml" sign-in >"$work/output" &
    login_pid=$!
    trap 'kill "$login_pid" 2>/dev/null || :; wait "$login_pid" || :; rm "$work/output"' EXIT
    {
        IFS= read -r heading
        IFS= read -r blank
        [ "$heading" = "Sign in at this address:" ] && [ -z "$blank" ] || exit 1
        IFS= read -r link
        printf %s "$link" >"$work/redirect"
        callback=$(jq -Rer 'capture("http%3A%2F%2F127\\.0\\.0\\.1%3A(?<port>[0-9]+)%2Fcallback").port | "http://127.0.0.1:" + . + "/callback"' "$work/redirect")
        local_consent "$callback" "$callback"
        request -K "$work/url" -o "$work/answer"
        cat >"$work/logged-in"
    } <"$work/output"
    wait "$login_pid"
    trap - EXIT
    rm "$work/output"
)
