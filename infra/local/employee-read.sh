#!/bin/sh
# Trusted local launcher, one approved synthetic read. Only the selector comes
# from stdin. Keep the binding, issuance receipts and two sessions server-side.
set -eu
umask 077
: "${APP_DEV_PORT_BASE:?isolated local ports required}"
[ "${ORBIT_WORK_SYNTHETIC:-}" = 1 ] || exit 2
. infra/local/ports.sh
compose_ports
dir=${ORBIT_READ_DIR:?private employee folder required}
case "$dir" in /*) ;; *) exit 2;; esac
stage=$(mktemp -d "$dir/.read.XXXXXXXX")
trap 'rm -rf -- "$stage"' EXIT
deny() { printf 'Read refused at %s\n' "$1" >&2; exit 2; }
issuer=http://localhost:$NYX_PORT
nyx=$issuer/api/v1
site=http://localhost:$SITE_PORT
hub=http://localhost:$GUILD_PORT
for name in binding execution business operator browser; do
    file=$dir/$name.json
    [ -f "$file" ] && [ ! -L "$file" ] || deny "$name"
    jq -cne --stream --rawfile raw "$file" '
        ($raw|fromjson) | select(type=="object" and [inputs]==[tostream])
    ' "$file" >"$stage/$name" 2>/dev/null || deny "$name"
done
cat >"$stage/request"
plan=$stage/binding
jq -ne --stream --rawfile raw "$stage/request" --slurpfile plans "$plan" --arg issuer "$issuer" '
    def uuid: type=="string" and test("^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}\\z");
    def guild($kind): type=="string" and test("^"+$kind+"_[0-7][0-9a-hjkmnp-tv-z]{25}\\z");
    def segment: type=="string" and test("^[A-Za-z0-9_-]{1,128}\\z");
    def selection:
        type=="object" and length>0 and all(to_entries[];
            (.key|test("^[A-Za-z][A-Za-z0-9_.-]*\\z")) and
            (.value|type=="string" and length>0 and (test("[\\x00-\\x1f\\x7f]")|not)));
    def matches($template):
        (split("/")|.[1:]) as $parts | ($template|split("/")|.[1:]) as $spec
        | startswith("/") and ($template|startswith("/")) and ($parts|length)>0
          and ($parts|length)==($spec|length) and all($parts[];segment)
          and all(range(0;$spec|length); . as $i |
            $parts[$i]==$spec[$i] or ($spec[$i]|test("^\\{[a-zA-Z0-9_]+\\}\\z")));
    $plans[0] as $p | ($raw|fromjson) as $r
    | select([inputs]==[$r|tostream] and $r==$p.request
        and ($r|del(.query)|keys)==["agent","connection","endpoint","method","organization","path","workspace"]
        and (($r|has("query")|not) or ($r.query|selection))
        and (if $p|has("maxBytes") then
             ($p.maxBytes|type=="number" and .>=1 and .<=9007199254740991 and .==floor)
             else ($r|has("query")|not) end)
        and $r.method=="GET" and ($r.path|matches($p.template))
        and $p.issuer==$issuer and ($p.baseUrl|test("^http://(localhost|127\\.0\\.0\\.1):[1-9][0-9]{0,4}\\z"))
        and ([$p.subject,$p.catalog,$p.executionKey,$p.businessKey,$r.organization,$r.connection,$r.endpoint]|all(uuid))
        and $p.executionKey!=$p.businessKey and ($p.node|segment) and ($p.slug|segment)
        and ($r.workspace|guild("wsp")) and ($r.agent|guild("agt"))
        and ($p.runtime|guild("rtm")) and ($p.member|guild("mem")) and ($p.department|guild("dep"))
        and ([$p.chart,$p.mapping,$p.grant]|all(type=="number" and .>=1 and .<=9007199254740991 and .==floor))
        and ($p.approvedAt|type=="number" and .>0 and .<=now)
        and ($p.until|type=="number" and .>now)) | true
' "$stage/request" >/dev/null 2>/dev/null || deny selector
# A first call can change the status of a linked key. Require the owner’s
# earlier successful observation before the employee makes any Guild request.
jq -e '
    . as $p | .executionStatus
    | .id==$p.executionKey and .state=="works" and .reason==null
      and (.since|sub("(\\.[0-9]+)?(Z|\\+00:00)$";"Z")|fromdateiso8601)<=$p.approvedAt
' "$plan" >/dev/null 2>/dev/null || deny activation
field() { jq -er ".$1" "$plan"; }
org=$(field request.organization)
ws=$(field request.workspace)
actor=$(field request.agent)
service=$(field request.connection)
key=$(field businessKey)
catalog=$(field catalog)
company=$site/api/v1/companies/$org
space=$hub/v1/workspaces/$ws
department=$company/workspaces/$ws/departments/$(field node)
# Reconstruct the query only from the private binding. Each parameter is
# encoded independently, so a value cannot supply another routing option.
query=$(jq -er '.request.query // {} | to_entries | sort_by(.key)
    | map("&"+.key+"="+(.value|@uri)) | join("")' "$plan") || deny selector
proxy="$nyx/proxy/s/$(field slug)$(field request.path)?_nyxid_via=$service$query"

# Data credentials are never used to inspect permissions, or vice versa.
for name in execution business; do
    # Compare the exact bytes from issuance, not a caller-supplied key label.
    digest=$(shasum -a 256 <"$stage/$name")
    [ "${digest%% *}" = "$(field "${name}Digest")" ] || deny "$name"
    jq -er --arg id "$(field "${name}Key")" '
        select(.id==$id and (.full_key|test("^[a-zA-Z0-9_.-]{16,}\\z")))
        | "Authorization: Bearer "+.full_key' "$stage/$name" >"$stage/$name.header" || deny "$name"
done
jq -er --arg subject "$(field subject)" '
    select(.user_id==$subject and (.access_token|test("^[a-zA-Z0-9_.-]+\\z")))
    | "Authorization: Bearer "+.access_token' "$stage/operator" >"$stage/operator.header" || deny operator
jq -er --arg subject "$(field subject)" '
    [.cookies[]|select(.name=="chrono-session" and .domain=="localhost" and .httpOnly==true)]
    | select(length==1 and (.[0].value|test("^[a-zA-Z0-9_.-]+\\z")))
    | "X-Orbit-Subject: "+$subject+"\nCookie: chrono-session="+.[0].value
' "$stage/browser" >"$stage/browser.header" || deny browser

get() {
    # The size budget belongs to the trusted caller, never to the selector.
    read_source=$1 check=$2 url=$3 predicate=$4
    set --
    if [ "$check" = proxy ]; then
        bytes=$(jq -r '.maxBytes // empty' "$plan") || deny selector
        [ -z "$bytes" ] || set -- --max-filesize "$bytes"
    fi
    code=$(curl -q --globoff --noproxy '*' --max-time 12 -sS "$@" -H "@$stage/$read_source.header" \
        -H 'Accept: application/json' -o "$stage/response" -w '%{http_code}' "$url") || deny "$check"
    [ "$code" = 200 ] || deny "$check/$code"
    jq -ne --stream --rawfile raw "$stage/response" --slurpfile binding "$plan" '
        ($raw|fromjson) as $v | select([inputs]==[$v|tostream]) | $binding[0] as $p
        | $p.request as $r | select($p.until>now) | $v | select('"$predicate"') | true' \
        "$stage/response" >/dev/null 2>/dev/null || deny "$check"
}
# The single-quoted filters use jq variables, never shell interpolation.
# shellcheck disable=SC2016
identity() {
    get execution employee "$space/agents/$actor" '
            .id==$r.agent and .owner=={type:"member",id:$p.member} and .runtime_id==$p.runtime
            and .state=="active" and .removed==null and .switched_off==null and .enabled==true and .calls_by_itself==true
            and .takes_work==true and .scopes==["work_perform"]
            and .key_ids==[$p.executionKey] and .keys==[$p.executionStatus]'
}
# shellcheck disable=SC2016
authorize() {
    identity
    get execution workspace "$space" '
        .id==$r.workspace and .state=="active" and .stopped==null and .owner=={type:"organization",id:$r.organization}'
    get execution member "$space/members?limit=200" '
        .next_cursor==null and ([.items[]|select(.id==$p.member or .subject==$p.subject)] |
            length==1 and (.[0]|.active==true and .id==$p.member and .subject==$p.subject
                and (.effective_role|IN("member","admin","owner"))))'
    get operator principal "$nyx/users/me" '.id==$p.subject and .is_active==true'
    get browser connection "$company/services/$service" '
        .issuer==$p.issuer and .subject==$p.subject and .organizationId==$r.organization
        and .serviceId==$r.connection and .slug==$p.slug'
    # Listing /keys may provision unrelated services. Orbit has already
    # checked uniqueness in the read-only user-services inventory.
    get operator organization "$nyx/keys/$service" '
        .id==$r.connection and .connected==true and .is_active==true and .status=="active" and .source=="catalog"
            and .catalog_service_id==$p.catalog and .slug==$p.slug and .credential_source.type=="org"
            and .credential_source.org_id==$r.organization and .credential_source.allowed==true'
    get operator service "$nyx/services/$catalog" '
        .id==$p.catalog and .slug==$p.slug and .is_active==true and .base_url==$p.baseUrl'
    get operator key "$nyx/api-keys/$key" '
        .id==$p.businessKey and .credential_source.type=="org" and .credential_source.allowed==true
        and .credential_source.org_id==$r.organization and .credential_source.role=="admin"
        and .purpose=="general" and .scheduled_write_enabled==false and .is_active==true and .scopes=="proxy"
        and .allow_all_services==false and .allow_all_nodes==false and .allow_auto_connected_services==false
        and .allowed_node_ids==[] and .allowed_service_ids==[$r.connection]
        and (.expires_at|sub("(\\.[0-9]+)?(Z|\\+00:00)$";"Z")|fromdateiso8601)>now'
    get operator operation "$nyx/api-keys/$key/operations" '
        length==1 and (.[0]|.service_id==$r.connection and .service_slug==$p.slug
            and .revision==$p.grant and .all_operations==false and .rules==[] and .inputs=={}
            and .endpoint_ids==[$r.endpoint] and
            ([.operations[]|select(.endpoint_id==$r.endpoint and .method==$r.method and .path==$p.template
                and .read_only==true and .changes_existing==false)]|length)==1)'
    get browser roster "$department" '
        .issuer==$p.issuer and .organizationId==$r.organization and .workspaceId==$r.workspace
        and .subject==$p.subject and .version==$p.chart and .mappedVersion==$p.chart
        and .node==$p.node and .revision==$p.mapping and .departmentId==$p.department
        and .state=="matched" and .ready==true and .differences==[]
        and ([.members[]|select(.type=="agent" and .id==$r.agent)]|length)==1'
    # The target endpoint also checks suspensions, departures and managed positions.
    # Guild and the destination do not share an atomic transaction with this read.
    get browser target "$department/target?version=$(field chart)" '
        .departmentId==$p.department and .revision==$p.mapping'
    identity
}
authorize
get business proxy "$proxy" 'type=="object"'
cat "$stage/response"
