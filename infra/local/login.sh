#!/bin/sh
# Exercise the local cluster's real OAuth endpoints with two isolated cookie jars.
set +x
set -eu
umask 077
state=${APP_DEV_STATE:?missing project-local NyxID state}
. infra/local/consent.sh

nyx=http://localhost:${NYX_PORT:-13921}
site=http://localhost:${SITE_PORT:-5173}
consent_origin=http://localhost:${NYX_WEB_PORT:-3000}
first=http://localhost:${API_A_PORT:-3001}/api/auth/nyxid
second=http://localhost:${API_B_PORT:-3002}/api/auth/nyxid
third=http://localhost:${API_C_PORT:-3003}/api/auth/nyxid

request() {
    curl -q --noproxy '*' --globoff --fail --silent --show-error --max-time 15 "$@"
}

case ${1:-compose} in
    compose) ;;
    browser)
        [ -n "${APP_DEV_PORT_BASE:-}" ] || exit 2 ;;
    lab|session)
        . infra/local/lab/identity/https.sh
        lab_identity_scope
        first=$site/api/auth/nyxid
        second=$first
        third=$first
        request() { lab_curl --fail --silent --show-error --max-time 15 "$@"; }
        ;;
    *) exit 2 ;;
esac
if [ "${1:-compose}" = compose ]; then
    lab_response() {
        expected=$1
        shift
        actual=$(curl -q --noproxy '*' --max-time 15 -sS -w '%{http_code}' "$@")
        echo "Local discussion HTTP $actual (expected $expected)"
        [ "$actual" = "$expected" ]
    }
fi
work=$(mktemp -d "$state/login.XXXXXX")
trap 'rm -rf "$work"' EXIT
trap 'exit 130' INT TERM HUP

check_session() {
    request -b "$work/$1.cookies" -o "$work/session" "$third/session"
    jq -e --slurpfile login "$work/$1.json" '
        .enabled and .user.subject == $login[0].user_id and (.user.subject | length > 0)
    ' "$work/session" >/dev/null || { echo "Unexpected session for $1 on API C" >&2; exit 1; }
}

sign_in() {
    echo "Checking local NyxID for $1"
    request -H 'Content-Type: application/json' --data-binary "@$state/keys/$1.json" \
        -o "$work/$1.json" "$nyx/api/v1/auth/login"
    jq -er '.access_token | select(length > 0) | "Authorization: Bearer " + .' \
        "$work/$1.json" > "$work/header"

    # Tokens and callback codes stay out of command arguments and logs.
    request -c "$work/$1.cookies" -o /dev/null -w '%{redirect_url}' \
        "$first/authorize" > "$work/redirect"
    local_consent "$site/api/auth/nyxid/callback" "$second/callback"
    request -b "$work/$1.cookies" -c "$work/$1.cookies" -o /dev/null -K "$work/url"
    check_session "$1"
}

sign_out() {
    request -b "$work/$1.cookies" -c "$work/$1.cookies" -H "Origin: $site" \
        -X POST -o /dev/null "$first/logout"
    request -b "$work/$1.cookies" -o "$work/session" "$third/session"
    jq -e '.enabled and has("user") and .user == null' "$work/session" >/dev/null ||
        { echo "Session still present after logout for $1" >&2; exit 1; }
}

lab_cookie() {
    jq -Rer -s '
        [split("\n")[] | split("\t") | select(.[5] == "__Host-chrono-session" and
            .[0] == "#HttpOnly_app.test" and .[1] == "FALSE" and .[2] == "/" and
            .[3] == "TRUE" and (.[6] | length > 0)) |
            .[5] + "=" + .[6]] | select(length == 1) | .[0]
    ' "$work/$1.cookies"
}

check_replicas() {
    # Use the same internal HTTP hop as Traefik after TLS termination. Send
    # the cookie via stdin so the API server never logs it in exec arguments.
    lab_cookie "$1" >"$work/secure"
    sed 's/^/Cookie: /' "$work/secure" >"$work/cookie-header"
    while read -r name ip; do
        kubectl exec -i deploy/nyxid -c backend -- curl -q --noproxy '*' -fsS \
            --max-time 8 -H @- "http://$ip:8080/api/auth/nyxid/session" \
            <"$work/cookie-header" >"$work/replica"
        jq -e --slurpfile login "$work/$1.json" '
            .enabled and .user.subject == $login[0].user_id and (.user.subject | length > 0)
        ' "$work/replica" >/dev/null
        echo "Session for $1 confirmed by $name"
        if [ -n "${2:-}" ]; then
            kubectl exec -i deploy/nyxid -c backend -- curl -q --noproxy '*' -fsS \
                --max-time 8 -H @- "http://$ip:8080/api/v1/threads/$2" \
                <"$work/cookie-header" >"$work/replica"
            jq -e --slurpfile original "$work/created" '.thread == $original[0].thread' \
                "$work/replica" >/dev/null
            echo "Private discussion confirmed by $name"
        fi
    done <"$work/pods"
}

check_private_discussion() {
    jq -er '"X-Chrono-Expected-Subject: " + (.user_id | @uri)' "$work/account.json" >"$work/subject"
    # A local discovery URL is never the hosted identity provider. Prove
    # hosted-only preconditions are rejected before exercising the local path.
    jq -e '.hostedNyxID == false' "$work/session" >/dev/null
    lab_response 409 -b "$work/account.cookies" -H "Origin: $site" -H "@$work/subject" \
        -H 'Content-Type: application/json' -o "$work/rejected" "$site/api/v1/threads" \
        --data '{"ownerType":"personal","visibility":"private","title":"Rejected","body":"Invalid precondition"}'
    jq -e '.error == "account_changed"' "$work/rejected" >/dev/null
    lab_response 201 -b "$work/account.cookies" -H "Origin: $site" \
        -H 'Content-Type: application/json' -o "$work/created" "$site/api/v1/threads" \
        --data '{"ownerType":"personal","visibility":"private","title":"Lab check","body":"Private test"}'
    thread=$(jq -er --slurpfile login "$work/account.json" '
        .thread | select(.ownerId == $login[0].user_id and .visibility == "private" and
            .body == "Private test" and .permissions.delete) | .id | select(test("^[0-9a-f]{24}$"))
    ' "$work/created")
    if [ "$1" = lab ]; then
        kubectl get pods -l app.kubernetes.io/name=api,lab=chrono-app -o json >"$work/api"
        jq -er '[.items[] | select(.metadata.deletionTimestamp == null and
            any(.status.conditions[]; .type == "Ready" and .status == "True"))]
            | select(length >= 3) | .[] | [.metadata.name,.status.podIP] | @tsv' "$work/api" >"$work/pods"
        check_replicas account "$thread"
    else
        for port in "$API_A_PORT" "$API_B_PORT" "$API_C_PORT"; do
            request -b "$work/account.cookies" -o "$work/replica" "http://localhost:$port/api/v1/threads/$thread"
            jq -e --slurpfile original "$work/created" '.thread == $original[0].thread' "$work/replica" >/dev/null
        done
    fi
    lab_response 404 -b "$work/second.cookies" -o /dev/null "$site/api/v1/threads/$thread"
    lab_response 204 -b "$work/account.cookies" -H "Origin: $site" \
        -X DELETE -o /dev/null "$site/api/v1/threads/$thread?expectedVisibility=private"
    echo "Private discussion created, hidden from the second account, and deleted."
}

if [ "${1:-compose}" = browser ]; then
    case ${APP_DEV_BROWSER_ACCOUNT:-account} in
        account) identity=account; browser_file=browser.json ;;
        second) identity=second; browser_file='second-browser.json' ;;
        *) echo 'Expected account or second' >&2; exit 2 ;;
    esac
    sign_in "$identity"
    jq -Rse '
        [split("\n")[] | split("\t") | select(.[0]=="#HttpOnly_localhost" and
            .[1]=="FALSE" and .[2]=="/" and .[5]=="chrono-session" and (.[6]|length)>0) |
            {domain:"localhost",path:"/",httpOnly:true,secure:false,sameSite:"Lax",
             expires:(.[4]|tonumber),name:.[5],value:.[6]}] | select(length==1) |
        {cookies:.,origins:[]}' "$work/$identity.cookies" >"$work/browser.json"
    mv "$work/browser.json" "$state/$browser_file"
    echo "Synthetic browser state saved in $state/$browser_file"
    exit 0
fi

if [ "${1:-compose}" = session ]; then
    sign_in second
    lab_cookie second >"$work/secure"
    jq -Re --slurpfile session "$work/session" '
        {cookie:., subject:$session[0].user.subject}
    ' "$work/secure" >"$work/session.json"
    if [ -L "$LAB_STATE/session.json" ]; then exit 2; fi
    if [ -e "$LAB_STATE/session.json" ]; then
        jq -es 'length == 2 and .[0].subject == .[1].subject and .[0].cookie != .[1].cookie' \
            "$LAB_STATE/session.json" "$work/session.json" >/dev/null 2>&1 ||
            { echo 'Could not confirm renewal for the same test account.' >&2; exit 1; }
    fi
    mv "$work/session.json" "$LAB_STATE/session.json"
    echo 'Lab session is ready for the load client.'
    exit 0
fi

sign_in account
sign_in second
jq -es '.[0].user_id != .[1].user_id' "$work/account.json" "$work/second.json" >/dev/null ||
    { echo "Local test accounts must be distinct" >&2; exit 1; }
check_private_discussion "${1:-compose}"
sign_out account
check_session second
if [ "${1:-compose}" = lab ]; then check_replicas second; fi
sign_out second
echo "Two distinct NyxID accounts and logout isolation verified."
