#!/bin/sh
# One small calibration only. Every invocation owns a new local Compose project.
set -eu
umask 077
export LC_ALL=C
. infra/local/ports.sh
. infra/local/guild-identity.sh
. infra/local/capacity-metrics.sh
sample_interval "${CAPACITY_PROFILE:-unpaced}" || { echo 'Expected unpaced or paced' >&2; exit 2; }
: "${CAPACITY_ENGINE:?pin a dedicated local engine}" "${DOCKER_CONTEXT:?local context required}"
: "${APP_DEV_PORT_BASE:?reserve fresh ports}" "${APP_DEV_REVISION:?full application commit required}"
[ -z "${DOCKER_HOST:-}${APP_DEV_STATE:-}" ] || exit 2
case $(docker context inspect "$DOCKER_CONTEXT" --format '{{.Endpoints.docker.Host}}') in
    unix:///*) ;;
    *) exit 2 ;;
esac
[ "$(docker info --format '{{.ID}}')" = "$CAPACITY_ENGINE" ] || exit 2
[ "$(git rev-parse --verify --end-of-options "$APP_DEV_REVISION^{commit}")" = "$APP_DEV_REVISION" ] || exit 2
git cat-file -e "$APP_DEV_REVISION:api/src/budget.rs"
compose_ports
APP_DEV_STATE="$PWD/.chrono-harness/state/app-dev/$APP_DEV_PORT_BASE"
[ ! -e "$APP_DEV_STATE" ] || { echo 'Existing project refused' >&2; exit 2; }
project=chrono-app-$(printf %s "$APP_DEV_STATE" | git hash-object --stdin | cut -c1-12)
root="$PWD/.chrono-harness/state/capacity"
mkdir -p "$root" "$PWD/.chrono-harness/state/app-dev"
mkdir "$APP_DEV_STATE"
report=$(mktemp -d "$root/sample.XXXXXXXX")
printf 'Capacity sample %s\n' "$report"
printf '%s\n' "$project" >"$report/project"
printf '%s\n' "$APP_DEV_REVISION" >"$report/application"
printf 'clients=2 rounds=50 writes=1 reads=2 interval_seconds=%s\n' "$interval" >"$report/plan"
git rev-parse HEAD >"$report/revision"
shasum -a 256 infra/local/capacity*.sh infra/local/compose.yaml infra/local/api.Dockerfile >"$report/inputs"
nyx=http://localhost:$NYX_PORT
site=http://localhost:$SITE_PORT
clients="$APP_DEV_STATE/sample"
work="$clients/private"
first='' second=''
finish() {
    status=$?
    trap - EXIT
    for child in "$first" "$second"; do
        if [ -n "$child" ]; then wait "$child" || status=1; fi
    done
    printf '%s\n' "$status" >"$report/exit"
    exit "$status"
}
trap finish EXIT
trap 'exit 130' INT TERM HUP
sh infra/local/cluster.sh up
[ "$(cat "$APP_DEV_STATE/server")" = "$CAPACITY_ENGINE" ]
mkdir "$clients" "$work"
request() { curl -q --noproxy '*' --globoff --max-time 15 -fsS "$@"; }
request "$site/api/nyxid/openapi.json" -o "$work/discovery"
jq -e '.paths["/api/v1/companies/{organization}/budget"]|
    [.get.operationId,.post.operationId]|select(.==["getCompanyBudget","applyBudgetEntry"])' \
    "$work/discovery" >"$report/discovery.json"

snapshot() {
    docker ps --filter "label=com.docker.compose.project=$project" --format '{{.Names}}' >"$work/names"
    [ "$(wc -l <"$work/names")" -eq 8 ]
    # Scope both commands to this project, including the resource measurements.
    set --
    while read -r name; do set -- "$@" "$name"; done <"$work/names"
    docker inspect --format '{{.Name}} {{.Id}} {{.Image}} {{.State.StartedAt}}' "$@" >"$work/snapshot"
    [ "$(wc -l <"$work/snapshot")" -eq 8 ]
    sort "$work/snapshot"
}
resources() {
    date -u +%FT%TZ >"$report/$1.at"
    xargs docker stats --no-stream --format '{{.Name}} {{.CPUPerc}} {{.MemUsage}} {{.NetIO}} {{.BlockIO}}' \
        <"$work/names" >"$report/$1.resources"
}
snapshot >"$report/before"
resources start

account_path() {
    tenant=$1
    client="$clients/$tenant"
    case $tenant in
        account) units=1 browser=browser.json ;;
        second) units=2 browser=second-browser.json ;;
        *) exit 2 ;;
    esac
}

prepare() {
    account_path "$1"
    mkdir "$client"
    request -H 'Content-Type: application/json' --data-binary "@$APP_DEV_STATE/keys/$tenant.json" \
        "$nyx/api/v1/auth/login" -o "$client/login"
    jq -er '"Authorization: Bearer "+.access_token' "$client/login" >"$work/header"
    jq -n --arg name "Sample $tenant" '{display_name:$name}' >"$work/input"
    nyx_create "$tenant-org" POST orgs
    org=$(jq -er .id "$clients/$tenant-org.json")
    APP_DEV_BROWSER_ACCOUNT="$tenant" APP_DEV_STATE="$APP_DEV_STATE" sh infra/local/login.sh browser
    jq -er '.cookies[0]|"Cookie: "+.name+"="+.value' "$APP_DEV_STATE/$browser" >"$client/browser.header"
    jq -er '"X-Orbit-Subject: "+.user_id' "$client/login" >>"$client/browser.header"
    request -H "@$client/browser.header" "$site/api/v1/companies" -o "$client/companies"
    jq -e --arg org "$org" --slurpfile p "$client/login" '
        select(.subject==$p[0].user_id and (.organizations|length)==1 and
          .organizations[0].organizationId==$org and .organizations[0].role=="admin" and
          .organizations[0].company==null)|{issuer,subject,name:"Sample"}' "$client/companies" >"$client/bind"
    binding=$(uuidgen | tr A-Z a-z)
    url="$site/api/v1/companies/$org"
    request -H "@$client/browser.header" -H "Origin: $site" -H 'Content-Type: application/json' \
        -X PUT --data-binary "@$client/bind" "$url/bindings/$binding" -o "$client/bound"
    jq -e --arg id "$org" --arg k "$binding" '.organizationId==$id and .requestId==$k' "$client/bound"
    jq '{issuer,subject,entry:{key:"open",period:202701,command:{kind:"open",currency:"USD",
        limits:{company:500,employee:500,department:500,project:500,root:500}}}}' "$client/bind" >"$client/open"
    request -H "@$client/browser.header" -H "Origin: $site" -H 'Content-Type: application/json' \
        --data-binary "@$client/open" "$url/budget" -o "$client/first"
    jq -e '.revision==1 and .balance.available==500' "$client/first"
    jq -c . "$client/first" >"$client/receipts"
}

prepare account
prepare second
jq -se '.[0].issuer==.[1].issuer and .[0].subject!=.[1].subject' "$clients/account/bind" "$clients/second/bind"
# Negative control before starting either measured client.
foreign=$(jq -er .id "$clients/second-org.json")
denied=$(curl -q --noproxy '*' -sS --max-time 8 -H "@$clients/account/browser.header" \
    -w '%{http_code}' -o "$work/denied" "$site/api/v1/companies/$foreign/budget?period=202701")
printf '%s\n' "$denied" >"$report/cross-tenant"
[ "$denied" = 404 ]

exercise() {
    account_path "$1"
    org=$(jq -er .id "$clients/$tenant-org.json")
    url="$site/api/v1/companies/$org"
    samples="$report/$tenant.samples"
    slot=0
    while [ "$slot" -lt 50 ]; do
        slot=$((slot+1))
        pace_round "$slot"
        jq -c --arg n "$slot" --argjson amount "$units" '
            {issuer,subject,entry:{period:202701,key:("sample-"+$n),command:{kind:"reserve",amount:$amount,
             scope:{department:"lab",project:"sample",employee:"fixture",root:("r-"+$n)}}}}' \
            "$client/bind" >"$client/input"
        timed_request write "$url/budget" --data-binary "@$client/input"
        jq -ec --slurpfile req "$client/input" --argjson slot "$slot" '
            select(.subject==$req[0].subject and .entry==$req[0].entry and .revision==($slot+1) and
              .balance.held==($slot*.entry.command.amount) and .costDelta==0)' "$client/reply" >>"$client/receipts"
        timed_request book "$url/budget?period=202701"
        jq -e --slurpfile confirmed "$client/receipts" '
            .receipts==$confirmed and .revision==($confirmed|length)' "$client/reply" >/dev/null
        timed_request detail "$url"
        jq -e --arg org "$org" --slurpfile b "$client/bind" '
            .organizationId==$org and .subject==$b[0].subject and .company.name=="Sample"' "$client/reply" >/dev/null
    done
}

# Only send the last known commit. A missing or wrong replay must not prevent
# the independent third replica from reporting which operations took effect.
replay() {
    request -H "@$client/browser.header" -H "Origin: $site" -H 'Content-Type: application/json' \
        --data-binary "@$client/input" "http://localhost:$API_A_PORT$api" -o "$client/replay" || return
    jq -e --slurpfile sent "$client/receipts" '.==$sent[-1]' "$client/replay" >"$report/$tenant.replay" || return
    jq '.entry.command.amount+=1' "$client/input" >"$client/changed" || return
    conflict=$(curl -q --noproxy '*' -sS --max-time 8 -H "@$client/browser.header" -H "Origin: $site" \
        -H 'Content-Type: application/json' --data-binary "@$client/changed" -o "$client/denial" \
        -w '%{http_code}' "http://localhost:$API_B_PORT$api") || return
    echo "$conflict" >"$report/$tenant.conflict" || return
    [ "$conflict" = 409 ]
}

audit() {
    account_path "$1"
    org=$(jq -er .id "$clients/$tenant-org.json")
    api="/api/v1/companies/$org/budget"
    replay_exit=0
    if [ "$2" = 0 ]; then replay || replay_exit=$?; fi
    request -H "@$client/browser.header" "http://localhost:$API_C_PORT$api?period=202701" -o "$client/final"
    jq -r '.receipts[1:][]|[.revision,.entry.key,.entry.command.amount,.balance.held]|@tsv' \
        "$client/final" >"$report/$tenant.entries"
    budget_sequence "$units" 50 <"$report/$tenant.entries"
    jq -e --slurpfile sent "$client/receipts" 'select(.receipts==$sent and .revision==51)|
        {revision,keys:([.receipts[].entry.key]|unique|length),balance:.receipts[-1].balance}' \
        "$client/final" >"$report/$tenant.audit"
    return "$replay_exit"
}

date -u +%FT%TZ >"$report/begin"
exercise account &
first=$!
exercise second &
second=$!
resources during
x=0 y=0
wait "$first" || x=$?
first=''
wait "$second" || y=$?
second=''
date -u +%FT%TZ >"$report/end"
printf '%s %s\n' "$x" "$y" >"$report/clients.exit"
resources finish
snapshot >"$report/after"
cmp "$report/before" "$report/after"
summary=0
summarize_samples "$report" || summary=$?
left=0 right=0
audit account "$x" &
first=$!
audit second "$y" &
second=$!
wait "$first" || left=$?
first=''
wait "$second" || right=$?
second=''
printf '%s %s\n' "$left" "$right" >"$report/audits.exit"
[ "$summary:$left:$right" = 0:0:0 ]
check_counts "$report"
[ "$x:$y" = 0:0 ]
echo 'Two-client sample reconciled. No capacity or soak verdict.'
