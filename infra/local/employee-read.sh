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
lock=
trap 'if [ -n "$lock" ]; then rmdir "$lock"; fi; rm -rf -- "$stage"' EXIT
deny() { printf 'Read refused at %s\n' "$1" >&2; exit 2; }
case "$#:${1:-}" in
    0:) mode='read';;
    1:--record) mode=record;;
    *) deny mode;;
esac
issuer=http://localhost:$NYX_PORT
nyx=$issuer/api/v1
site=http://localhost:$SITE_PORT
hub=http://localhost:$GUILD_PORT
read_config() {
    file=$dir/$1.json
    [ -f "$file" ] && [ ! -L "$file" ] || deny "$1"
    jq -cne --stream --rawfile raw "$file" '
        ($raw|fromjson) | select(type=="object" and [inputs]==[tostream])
    ' "$file" 2>/dev/null || deny "$1"
}
for name in binding execution business operator browser; do
    read_config "$name" >"$stage/$name"
done
cat >"$stage/request"
plan=$stage/binding
if [ "$mode" = record ]; then
    jq -e '
        def path_parts: type=="array" and all(.[];
            (type=="string" and test("^[a-zA-Z0-9_.-]+\\z")) or
            (type=="number" and .>=0 and .<=9007199254740991 and floor==.));
        def scalar: (type=="string" and length>0) or
            (type=="number" and fabs<=9007199254740991 and floor==.);
        has("maxBytes") and (.capture |
            (del(.links)|keys)==["fields","key","match","rows","version","view"]
            and ((has("links")|not) or (.links|type=="array" and length>0 and length<=64
                and (unique_by(.edge,.target)|length)==length
                and all(.[]; keys==["edge","state","target","view"] and
                    (.target|type=="string" and test("^[a-f0-9]{24}\\z")) and
                    ([.edge,.view,.state]|all(type=="string" and length>0)))))
            and (.key|test("^[A-Za-z0-9_-]{1,100}\\z"))
            and (.version|type=="number" and .>=1 and floor==. and .<=9007199254740991)
            and (.view|type=="string" and length>0)
            and (.rows|path_parts)
            and (.match|type=="array" and length>0 and all(.[];
                keys==["equals","path"] and (.path|path_parts and length>0) and (.equals|scalar)))
            and (.fields|type=="object" and length>0 and all(.[];
                type=="array" and length>0 and all(.[];
                    .=={observedAt:true} or (keys==["literal"] and (.literal|type=="string"))
                    or (keys==["path"] and (.path|path_parts and length>0))))
                and any(.[][];has("path"))))
    ' "$plan" >/dev/null 2>&1 || deny capture
else
    jq -e 'has("capture")|not' "$plan" >/dev/null || deny mode
fi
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
if [ "$mode" = read ]; then
    get business proxy "$proxy" 'type=="object"'
    cat "$stage/response"
    exit
fi

# Only the local controller can opt into this mode. Check the published
# columns before any service read. The API checks the revision on commit.
blueprint=$company/blueprint
token=$(field capture.key)
receipt=$blueprint/operations/$token
saved=$dir/record-$token.json
mkdir "$saved.lock" 2>/dev/null || deny busy
lock=$saved.lock
if [ -f "$saved" ]; then
    jq -e --slurpfile plan "$plan" '.binding==$plan[0]' "$saved" >/dev/null || deny conflict
else
    # Never adopt a pre-existing key, even for an apparently identical row.
    code=$(curl -q --globoff --noproxy '*' --max-time 12 -sS -H "@$stage/browser.header" \
        -H 'Accept: application/json' -o "$stage/response" -w '%{http_code}' "$receipt") || deny lookup
    [ "$code" = 404 ] || deny "lookup/$code"
    get browser destination "$blueprint" 'type=="object"'
    jq -e --slurpfile plan "$plan" '
        def unique_row: if length==1 then .[0] else error("ambiguous") end;
        $plan[0].capture as $c | select(.published==$c.version) | . as $workspace
        | [.versions[]|select(.revision==$c.version)] | unique_row | select(.draft!=null) | .definition
        | . as $definition
        | ([.views[]|select(.key==$c.view)] | unique_row) as $v
        | [.objects[]|select(.key==$v.object)] | unique_row
        | . as $o | select(all(.fields[]; .key as $k | .required==false or ($c.fields|has($k))))
        | ($c.links // []) as $links
        | select(all($links[]; . as $link
            | ([$definition.edges[]|select(.key==$link.edge)] | unique_row) as $edge
            | ([$definition.views[]|select(.key==$link.view)] | unique_row) as $view
            | ([$definition.objects[]|select(.key==$edge.to)] | unique_row) as $type
            | ([$workspace.instances[]|select(.id==$link.target)] | unique_row) as $target
            | ([$workspace.views[]|select(.key==$link.view)] | unique_row
                | [.rows[]|select(.id==$link.target)] | unique_row) as $row
            | $edge.from==$o.key and $edge.to==$view.object and $edge.to==$target.record.object
              and ($edge.maxTargets|type=="number" and floor==. and .>0 and .<=64)
              and ([$links[]|select(.edge==$link.edge)]|length)<=$edge.maxTargets
              and $target.version==$c.version and $target.state==$link.state and $row.state==$link.state
              and ([$type.states[]|select(.key==$link.state)]|length)==1
              and all($view.columns[]; . as $k | ($target.record.values|has($k))==($row.values|has($k))
                  and $target.record.values[$k]==$row.values[$k])))
        | {revision:$workspace.revision,object:$o.key,links:[$links[]|{edge,target}],fields:[$c.fields|keys[] as $k |
            select([$v.columns[]|select(.==$k)]|length==1)
            | [$o.fields[]|select(.key==$k)] | unique_row
            | select(.fieldType.kind|IN("text","dateTime","choice"))]}
        | select((.fields|length)==($c.fields|length))
    ' "$stage/response" >"$stage/destination" 2>/dev/null || deny destination
    get business proxy "$proxy" 'type=="object"'
    jq -e --slurpfile plan "$plan" --slurpfile dest "$stage/destination" '
        def render: if type=="string" and test("\\S") then .
            elif type=="number" and fabs<=9007199254740991 and floor==. then tostring
            else error("missing value") end;
        $plan[0].capture as $c | $dest[0] as $d | (now|todateiso8601) as $at
        | getpath($c.rows) | select(type=="array")
        | [.[]|select(type=="object")|. as $row |
            select(all($c.match[]; . as $m | ($row|getpath($m.path))==$m.equals))]
        | select(length==1) | .[0] as $row
        | reduce $d.fields[] as $f ({}; .[$f.key]=(
            [$c.fields[$f.key][] |
                if .observedAt then $at elif has("literal") then .literal
                else .path as $path | $row | getpath($path) | render end] | join("")
            | . as $value | if $f.fieldType.kind=="choice" then select($f.fieldType.options|index($value)!=null)
                elif $f.fieldType.kind=="dateTime" then select(utf8bytelength<=35)
                else select(test("\\S") and utf8bytelength<=2000) end))
        | select(keys==($c.fields|keys))
        | {expectedRevision:$d.revision,change:{kind:"create",version:$c.version,
            record:{object:$d.object,values:.,links:$d.links}}}
    ' "$stage/response" >"$stage/command" 2>/dev/null || deny projection
    authorize
    read_config binding >"$stage/current"
    cmp -s "$plan" "$stage/current" || deny conflict
    jq -ne --slurpfile plan "$plan" --slurpfile command "$stage/command" '
        select($plan[0].until>now) | {binding:$plan[0],command:$command[0]}
    ' >"$stage/pending" || deny expired
    # Reserve the key before sending. After any uncertain outcome callers
    # can only recover this operation, never sample again or resubmit.
    mv "$stage/pending" "$saved"
    code=$(curl -q --globoff --noproxy '*' --max-time 12 -sS --data-binary "@$stage/command" \
        -H 'Content-Type: application/json' -H "Origin: $site" -H "Idempotency-Key: $token" \
        -H "@$stage/browser.header" -H 'Accept: application/json' -o "$stage/posted" \
        -w '%{http_code}' "$blueprint") || deny pending
    [ "$code" = 200 ] || deny "commit/$code"
fi
get browser receipt "$receipt" 'type=="object"'
if [ -f "$stage/posted" ]; then
    jq -ne --stream --rawfile raw "$stage/posted" --slurpfile receipt "$stage/response" '
        ($raw|fromjson) as $v | [inputs]==[$v|tostream] and $v==$receipt[0]
    ' "$stage/posted" >/dev/null 2>&1 || deny receipt
fi
mv "$stage/response" "$stage/receipt"
get browser readback "$blueprint" 'type=="object"'
jq -e --slurpfile saved "$saved" --slurpfile receipt "$stage/receipt" '
    $saved[0].binding.capture as $c | $saved[0].command as $op | $receipt[0] as $r
    | select($r.version==$c.version and $r.revision==$op.expectedRevision+1
        and ($r.instance|test("^[0-9a-f]{24}\\z")) and .revision>=$r.revision and .published==$c.version)
    | [.instances[]|select(.id==$r.instance)] as $items
    | select(($items|length)==1 and $items[0].version==$c.version and $items[0].record==$op.change.record)
    | [.views[]|select(.key==$c.view)] | select(length==1)
    | [.[0].rows[]|select(.id==$r.instance)] | select(length==1 and .[0].values==$op.change.record.values)
    | $r | {revision,version,instance}
' "$stage/response" >"$stage/verified" 2>/dev/null || deny readback
cat "$stage/verified"
