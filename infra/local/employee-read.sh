#!/bin/sh
# Trusted local launcher, one approved synthetic selection. Only the selector comes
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
total=0
trap 'if [ -n "$lock" ]; then rmdir "$lock"; fi; rm -rf -- "$stage"' EXIT
deny() {
    printf 'Read refused at %s\n' "$1" >&2
    if [ "$total" -gt 1 ]; then
        printf 'Verified %s/%s rows. Check original receipts before continuing.\n' "$index" "$total" >&2
    fi
    exit 2
}
case "$#:${1:-}" in
    0:) mode='read';;
    1:--record) mode=record;;
    1:--resume) mode=resume;;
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
if [ "$mode" != read ]; then
    jq -e '
        def path_parts: type=="array" and all(.[];
            (type=="string" and test("^[a-zA-Z0-9_.-]+\\z")) or
            (type=="number" and .>=0 and .<=9007199254740991 and floor==.));
        def scalar: (type=="string" and length>0) or
            (type=="number" and fabs<=9007199254740991 and floor==.);
        def source: path_parts and length>0;
        def matcher: keys==["equals","path"] and (.path|source) and (.equals|scalar);
        def fields($paged;$ranked): type=="object" and length>0 and all(.[];
            type=="array" and length>0 and all(.[];
                .=={observedAt:true} or (keys==["literal"] and (.literal|type=="string"))
                or (keys==["path"] and (.path|source))
                or ($ranked and .=={ranked:true})
                or ($paged and keys==["end","more"] and all(.[];type=="string" and length>0))));
        (.request.query // {}) as $query |
        def seconds: type=="number" and floor==. and .>=0 and .<=9007199254740991;
        def projection($c;$paged):
                ((has("ranked")|not) or (.ranked |
                    keys==["field","format","id","kind","order"]
                    and ([.field,.kind,.id]|all(type=="string" and test("^[a-zA-Z0-9_.-]+\\z")))
                    and .id!=.kind and (.format|IN("digits","text"))
                    and (.order|type=="array" and length>0 and length<=64 and (unique|length)==length
                        and all(.[];type=="string" and test("\\S")))))
                and (.ranked as $ranked | (has("variants")|not) or (.variants|type=="array" and length>0 and length<=64 and all(.[];
                    keys==["fields","when"] and (.fields|fields($paged;$ranked))
                    and (.when|matcher or (keys==["absent","path"] and .absent==true and (.path|source)))
                    and (.fields|keys|all(.[];. as $k | $c.fields|has($k)|not)))));
        def pagination:
            . as $c | (.key|length<=97) and (.page |
                (del(.variants,.follow,.sampling,.ranked)|keys)==["count","errors","identity","limit","next","stable"]
                and (.limit|type=="number" and .==floor and .>=1 and .<=64)
                and projection($c;true)
                and ((has("sampling")|not) or (.sampling |
                    keys==["at","created","futureSeconds","minGapSeconds","repeatBeforeSeconds"]
                    and ([.at,.created]|all(type=="string" and length>0) and (unique|length)==2)
                    and (.minGapSeconds|seconds) and (.repeatBeforeSeconds|seconds and .>0)
                    and (.futureSeconds|seconds) and ($c.fields[.at]==[{observedAt:true}])
                    and ($c.fields[.created]|length==1 and (.[0]|has("path")))
                    and (.created as $date | $c.page.stable|index($date)!=null)))
                and ((has("follow")|not) or (.follow |
                    keys==["pages","parameter"] and (.pages|type=="number" and .==floor and .>=2 and .<=64)
                    and (.parameter|type=="string" and test("^[A-Za-z][A-Za-z0-9_.-]*\\z")
                        and (. as $k | $query|has($k)|not))))
                and ([.count,.next,.errors]|all(source) and (unique|length)==3)
                and (.identity|type=="string" and length>0 and . as $k |
                    $c.fields[$k]|type=="array" and any(.[];has("path")))
                and (.stable|type=="array" and (unique|length)==length and all(.[];type=="string" and length>0)));
        has("maxBytes") and (.capture |
            (del(.links,.page,.single)|keys)==["fields","key","match","rows","version","view"]
            and ((has("links")|not) or (.links|type=="array" and length>0 and length<=64
                and (unique_by(.edge,.target)|length)==length
                and all(.[]; (del(.compare)|keys)==["edge","state","target","view"] and
                    ((has("compare")|not) or (.compare|type=="object" and length>0 and length<=32
                        and all(.[];type=="array" and any(.[];has("path")) and all(.[];
                            (keys==["literal"] and (.literal|type=="string")) or
                            (keys==["path"] and (.path|source)))))) and
                    (.target|type=="string" and test("^[a-f0-9]{24}\\z")) and
                    ([.edge,.view,.state]|all(type=="string" and length>0)))))
            and (.key|test("^[A-Za-z0-9_-]{1,100}\\z"))
            and (.version|type=="number" and .>=1 and floor==. and .<=9007199254740991)
            and (.view|type=="string" and length>0)
            and (.rows|path_parts)
            and (.match|type=="array" and length>0 and all(.[];matcher))
            and (has("page") as $paged | (.page // .single).ranked as $ranked | (.fields|fields($paged;$ranked) and any(.[][];has("path")))
                and (if has("single") then
                    . as $c | ($paged|not) and (.single | (del(.variants,.ranked)|keys)==["errors"]
                        and (.errors|source and .!=$c.rows) and projection($c;false))
                elif $paged then pagination else true end)))
    ' "$plan" >/dev/null 2>&1 || deny capture
else
    jq -e 'has("capture") or has("read") | not' "$plan" >/dev/null || deny mode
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
    set -- "$@" -H "@$stage/$read_source.header" -H 'Accept: application/json' -o "$stage/response" -w '%{http_code}'
    if [ "$check" = proxy ] && [ -f "$stage/next.url" ]; then
        set -- "$@" --config "$stage/next.url"
    else
        set -- "$@" "$url"
    fi
    code=$(curl -q --globoff --noproxy '*' --max-time 12 -sS "$@") || deny "$check"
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
check_unused() {
    code=$(curl -q --globoff --noproxy '*' --max-time 12 -sS -H "@$stage/browser.header" \
        -H 'Accept: application/json' -o "$stage/response" -w '%{http_code}' "$1") || deny lookup
    [ "$code" = 404 ] || deny "lookup/$code"
}
recheck() {
    authorize
    read_config binding >"$stage/current"
    cmp -s "$plan" "$stage/current" || deny conflict
    if jq -e 'has("read")' "$plan" >/dev/null; then
        # Published versions are immutable. Never continue a selection on a
        # replacement publication, including after a partial write.
        # shellcheck disable=SC2016
        get browser publication "$blueprint" '.published==$p.capture.version'
    fi
    jq -e '.until>now' "$plan" >/dev/null || deny expired
}
fresh=false
# A page generates multiple *distinct* requests, each with a complete set
# of live permission checks. Pace those requests outside the check/send gap.
spacing=${ORBIT_READ_SPACING_SECONDS:-20}
case "$spacing" in *[!0-9]*|?????*) deny spacing;; esac
if [ -f "$saved" ]; then
    jq -e --slurpfile plan "$plan" '.binding==$plan[0]' "$saved" >/dev/null || deny conflict
    if [ "$mode" = resume ]; then
        jq -e '.binding.capture.page!=null' "$saved" >/dev/null || deny mode
    fi
else
    [ "$mode" = record ] || deny mode
    check_unused "$receipt"
    get browser destination "$blueprint" 'type=="object"'
    jq -e --slurpfile plan "$plan" '
        def unique_row: if length==1 then .[0] else error("ambiguous") end;
        $plan[0].capture as $c | select(.published==$c.version) | . as $workspace
        | [.versions[]|select(.revision==$c.version)] | unique_row | select(.draft!=null) | .definition
        | . as $definition
        | ([.views[]|select(.key==$c.view)] | unique_row) as $v
        | [.objects[]|select(.key==$v.object)] | unique_row
        | . as $o
        | ([($c.page // $c.single).variants[]?.fields] | if length==0 then [{}] else . end) as $variants
        | [$variants[] | $c.fields + .] as $options
        | select(all($options[]; . as $opt |
            all($o.fields[]; .key as $k | .required==false or ($opt|has($k)))))
        | ($options|add|keys) as $keys
        # Local approval pins one endpoint and one exact request. The
        # publication can restrict that choice, never supply it.
        | $plan[0] as $p
        | ($c.links // []) as $links
        # A single-row selection can reuse an exact match as evidence for a
        # visible column. Never run a template expression or read hidden data.
        | def matches_member($rule; $required):
            . as $item | $required.memberOf as $m
            | if $m==null then ($item|has("compare")|not) else
                ([$rule.links[]|select(.edge==$m.group)]|unique_row) as $base
                | ([$links[]|select(.edge==$m.group)]|unique_row) as $group
                | ([$workspace.instances[]|select(.id==$group.target)]|unique_row) as $set
                | ([$definition.edges[]|select(.key==$m.edge)]|unique_row) as $edge
                | ([$definition.views[]|select(.key==$item.view)]|unique_row) as $view
                | ([$workspace.views[]|select(.key==$item.view)]|unique_row
                    | [.rows[]|select(.id==$item.target)]|unique_row) as $row
                | ([$set.record.links[]|select(.edge==$m.edge)|.target]) as $ids
                | $base.memberOf==null and $group.target!=$item.target and $c.page==null and $rule.limit==1
                  and $edge.from==$set.record.object and $edge.to==$view.object
                  and ($ids|length>0 and length<=$edge.maxTargets and (unique|length)==length
                      and index($item.target)!=null)
                  and ($m.fields|sort)==($item.compare|keys)
                  and ([$item.compare[][]|select(has("path"))|.path]|unique)==([$c.match[].path]|sort)
                  and all($m.fields[]; . as $key |
                      ($view.columns|index($key)!=null) and ($row.values[$key]|type=="string")
                      and $row.values[$key]==([$item.compare[$key][]|
                          if has("literal") then .literal else .path as $path
                              | [$c.match[]|select(.path==$path)]|unique_row|.equals|tostring end] | join("")))
              end;
          select(if ($definition|has("reads")) or ($p|has("read")) then
            ($p.read|type=="object" and keys==["key","operation","service"])
            and ($definition.reads|type=="array")
            and ([$definition.reads[]|select(.key==$p.read.key)]|unique_row
                | . as $rule
                | .service==$p.read.service and .operation==$p.read.operation
                and .role==$p.node and .view==$c.view and ($definition.roles|index($rule.role)!=null)
                and (.fields|sort)==$keys and (.limit|type=="number" and .>=($c.page.limit // 1))
                # A portable link is required exactly once. Its target ID
                # comes only from the locally approved private binding.
                and ((.links // []) as $required
                    | ($required|type=="array" and (unique_by(.edge)|length)==length)
                    and ($required|map(del(.memberOf))|sort_by(.edge))==([$links[]|{edge,view,state}]|sort_by(.edge))
                    and all($required[]; . as $req |
                        [$links[]|select(.edge==$req.edge)] | unique_row | matches_member($rule; $req)))
                and (.choices|type=="array" and all(.[]; . as $choice |
                    all($options[]; .[$choice.field] as $parts |
                        ($parts|type=="array" and length==1 and (.[0]|keys==["literal"]))
                        and ($choice.options|index($parts[0].literal)!=null)))))
          else all($links[];has("compare")|not) end)
        | select(all($c.page.stable[]?; . as $k | $keys|index($k)!=null))
        | select(all($links[]; . as $link
            | ([$definition.edges[]|select(.key==$link.edge)] | unique_row) as $edge
            | ([$definition.views[]|select(.key==$link.view)] | unique_row) as $view
            | ([$definition.objects[]|select(.key==$edge.to)] | unique_row) as $type
            | ([$workspace.instances[]|select(.id==$link.target)] | unique_row) as $target
            | ([$workspace.views[]|select(.key==$link.view)] | unique_row
                | [.rows[]|select(.id==$link.target)] | unique_row) as $row
            | $edge.from==$o.key and $edge.to==$view.object and $edge.to==$target.record.object
              and ($workspace.templates.paused|type=="array" and index($link.target)==null)
              and ($edge.maxTargets|type=="number" and floor==. and .>0 and .<=64)
              and ([$links[]|select(.edge==$link.edge)]|length)<=$edge.maxTargets
              and $target.version==$c.version and $target.state==$link.state and $row.state==$link.state
              and ([$type.states[]|select(.key==$link.state)]|length)==1
              and all($view.columns[]; . as $k | ($target.record.values|has($k))==($row.values|has($k))
                  and $target.record.values[$k]==$row.values[$k])))
        | {revision:$workspace.revision,object:$o.key,links:[$links[]|{edge,target}],fields:[$keys[] as $k |
            select([$v.columns[]|select(.==$k)]|length==1)
            | [$o.fields[]|select(.key==$k)] | unique_row
            | select(.fieldType.kind|IN("text","dateTime","choice"))]}
        | select((.fields|length)==($keys|length))
        | $c.page.sampling as $s
        | if $s then
            select(([.fields[]|select(.key==$s.at or .key==$s.created)] |
                length==2 and all(.[]; .fieldType.kind=="dateTime")))
          else . end
        | if $c.page then
            ($c.page.stable + [$c.page.identity] + (if $s then [$s.at] else [] end)) as $keep
            | ([$workspace.views[]|select(.key==$c.view)]|unique_row|.rows) as $rows
            | if $s then
                ([$workspace.instances[]|select(.record.object==$o.key and .version==$c.version)]) as $all
                | select(($rows|length)==($all|length) and ($rows|unique_by(.id)|length)==($rows|length)
                    and ($workspace.templates.paused|type=="array"))
                | INDEX($all[];.id) as $byId
                | select(($byId|length)==($all|length) and all($rows[]; . as $r | $byId[$r.id] as $i
                    | $i!=null and ($r.values[$c.page.identity]|type=="string" and test("\\S"))
                     and all($keep[]; . as $k | ($r.values|has($k))==($i.record.values|has($k))
                        and $r.values[$k]==$i.record.values[$k])))
                | .held=[$rows[] | select(.id as $id | $workspace.templates.paused | index($id)!=null) | .values[$c.page.identity]]
              else . end
            | .previous=([$rows[].values |
                with_entries(select(.key as $k | $keep|index($k)!=null))])
          else . end
    ' "$stage/response" >"$stage/destination" 2>/dev/null || deny destination
    # Project and validate every authorized page before reserving any write.
    # Cursors and unselected columns stay in the private, short-lived stage.
    echo '{"commands":[],"pages":[],"cursors":[],"seen":[]}' >"$stage/batch"
    while :; do
        get business proxy "$proxy" 'type=="object"'
        jq -e --slurpfile plan "$plan" --slurpfile dest "$stage/destination" --slurpfile batch "$stage/batch" '
        def render: if type=="string" and test("\\S") then .
            elif type=="number" and fabs<=9007199254740991 and floor==. then tostring
            else error("missing value") end;
        def missing($path): getpath($path[:-1]) | (type=="object" or type=="array") and (has($path[-1])|not);
        def matches($m): if $m.absent then missing($m.path) else getpath($m.path)==$m.equals end;
        def timestamp:
            test("^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}(\\.[0-9]+)?(Z|[+-]([01][0-9]|2[0-3]):[0-5][0-9])\\z")
            and (.[0:19]+"Z" | . == (fromdateiso8601|todateiso8601));
        # Samples are stamped at whole seconds. Keep a nonzero fraction as
        # a separate comparison bit, even for nanoseconds or zone offsets.
        def elapsed($clock):
            if (type!="string" or (timestamp|not)) then error("invalid sample date") end
            | . as $stamp | .[-6:] as $zone
            | (if endswith("Z") then 0 else
                ($zone[1:3]|tonumber) as $hour | ($zone[4:6]|tonumber) as $minute
                | if $hour>23 or $minute>59 then error("invalid offset") end
                | ($hour*3600+$minute*60)*(if $zone[:1]=="-" then -1 else 1 end) end) as $shift
            | [$clock-($stamp[:19]+"Z"|fromdateiso8601)+$shift,
               (if $stamp[19:]|test("^\\.[0-9]*[1-9]") then -1 else 0 end)];
        def classify($p;$d;$at):
            . as $row | $p.sampling as $s
            | [$d.previous[]|select(.[$p.identity]==$row[$p.identity])] as $old
            | if (all($old[]; . as $prior | all($p.stable[]; . as $k |
                  ($prior|has($k)|not) or $prior[$k]==$row[$k]))|not) then error("source changed") end
            | if $s then
                ($at|fromdateiso8601) as $clock
                | ($row[$s.created]|elapsed($clock)) as $age
                | ([$s.repeatBeforeSeconds,0]) as $end
                | ([$old[]|.[$s.at]|elapsed($clock)] | min) as $gap
                | if ($d.held|index($row[$p.identity]))!=null or $age<[(-$s.futureSeconds),0] or
                     ($gap!=null and $gap<[0,0]) then error("invalid history") end
                | {row:$row,stop:($age>$end),
                   skip:(if $gap==null then null elif $age>=$end then "aged"
                         elif $gap<[$s.minGapSeconds,0] then "recent" else null end)}
              else {row:$row} end;
        # Sort only the projected copy after the original scope check. A
        # repeated kind would make the primary member depend on wire order.
        def ranked($r):
            if $r==null or (has($r.field)|not) then .
            elif (.[$r.field]|type)!="array" then error("invalid collection")
            elif (.[$r.field]|length)==0 then del(.[$r.field])
            else .[$r.field] |= (
                if length>($r.order|length) or (unique_by(.[$r.kind])|length)!=length
                   or any(.[]; .[$r.kind] as $kind |
                       ($kind|type)!="string" or ($r.order|index($kind))==null or
                       (.[$r.id]|type!="string" or
                        (if $r.format=="digits" then test("^[0-9]+\\z") else test("\\S") end|not)))
                then error("ambiguous collection") end
                | sort_by(.[$r.kind] as $kind | $r.order|index($kind))) end;
        def extra($page):
            . as $row | if $page.variants then
                [$page.variants[]|select(.when as $m | $row | matches($m))|.fields]
                | if length==1 then .[0] else error("unclassified row") end
            else {} end;
        def project($c;$d;$at;$more):
            ($c.page // $c.single) as $mode | $mode.ranked as $r | ranked($r)
            | . as $row | ($c.fields + extra($mode)) as $fields
            | reduce ($d.fields[]|select(.key as $k|$fields|has($k))) as $f ({}; .[$f.key]=(
                [$fields[$f.key][] |
                    if .observedAt then $at elif has("literal") then .literal
                    elif .ranked then ([$row[$r.field][]? | [.[$r.kind],.[$r.id]]] | tojson)
                    elif has("more") then (if $more then .more else .end end)
                    else .path as $path | $row | getpath($path) | render end] | join("")
                | . as $value | if $f.fieldType.kind=="choice" then select($f.fieldType.options|index($value)!=null)
                    elif $f.fieldType.kind=="dateTime" then select(utf8bytelength<=35 and ($mode==null or timestamp))
                    else select(test("\\S") and utf8bytelength<=2000) end))
            | if keys==($fields|keys) then . else error("incomplete row") end;
        $plan[0].capture as $c | $c.page as $p | $dest[0] as $d | (now|todateiso8601) as $at
        | . as $response
        | if $c.single then
            select(missing($c.single.errors) or getpath($c.single.errors)==[])
            | getpath($c.rows) | select(type=="object") | [.]
          else getpath($c.rows) | select(type=="array") end
        | length as $size
        | [.[]|select(type=="object" and (. as $row|all($c.match[]; . as $m | $row|matches($m))))]
        | if $p then
            select(length==$size and $size<=$p.limit and ($response|getpath($p.count))==$size)
            | select($response|(missing($p.errors) or getpath($p.errors)==[]))
            | {rows:.,cursor:($response|if missing($p.next) then null
                elif (getpath($p.next)|type=="string" and test("\\S") and (test("[\\x00-\\x1f\\x7f]")|not))
                then getpath($p.next) else error("bad cursor") end)}
          else select(length==1) | {rows:.,cursor:null} end
        | .cursor as $cursor | ($cursor!=null) as $more | $batch[0] as $b
        | [.rows[]|project($c;$d;$at;$more)]
        | ($b.seen + map(.[$p.identity // ""])) as $seen
        | (if $p then
            select(length==$size and ($seen|length)<=$p.limit and ($seen|unique|length)==($seen|length))
            | select(($b.cursors|index($cursor))==null)
            | map(classify($p;$d;$at))
          else select(length==1) | map({row:.}) end) as $checked
        | [$checked[]|select(.skip==null)|.row]
        | to_entries | map({expectedRevision:($d.revision+($b.commands|length)+.key),change:{kind:"create",version:$c.version,
            record:{object:$d.object,values:.value,links:$d.links}}})
        | if $p then {binding:$plan[0],commands:($b.commands+.),more:$more,attempted:0}
            | if $p.follow or $p.sampling then
                .pages=($b.pages+[{count:($checked|map(select(.skip==null))|length),at:$at,more:$more}+
                  (if $p.sampling then {recent:($checked|map(select(.skip=="recent"))|length),
                     aged:($checked|map(select(.skip=="aged"))|length),pastWindow:any($checked[];.stop)}
                   else {} end)])
                | if $p.follow and $more and (.pages|length)<$p.follow.pages and ($seen|length)<$p.limit
                     and (.pages[-1].pastWindow|not)
                  then .cursors=($b.cursors+[$cursor]) | .seen=$seen else . end
              else . end
          else {binding:$plan[0],command:.[0]} end
        ' "$stage/response" >"$stage/pending" 2>/dev/null || deny projection
        follow=$(jq -er 'has("cursors")|tostring' "$stage/pending") || deny projection
        [ "$follow" = true ] || break
        mv "$stage/pending" "$stage/batch"
        jq -er --arg base "$proxy" '
            "url = "+(($base+"&"+.binding.capture.page.follow.parameter+"="+(.cursors[-1]|@uri))|@json)
        ' "$stage/batch" >"$stage/next.url" || deny projection
        sleep "$spacing"
        recheck
    done
    recheck
    mv "$stage/pending" "$saved"
    fresh=true
fi

# An ordinary replay only recovers known requests. Explicit continuation can
# start a new row only after all earlier receipts and projections agree.
base=$token
total=$(jq -er 'if .binding.capture.page then .commands|length else 1 end' "$saved")
attempted=$(jq -er '.attempted // 1' "$saved")
index=0
: >"$stage/verified"
while [ "$index" -lt "$total" ]; do
    if [ "$index" -gt 0 ]; then
        token=$base"_"$((index+1))
        if [ "$index" -ge "$attempted" ] && { [ "$fresh" = true ] || [ "$mode" = resume ]; }; then
            sleep "$spacing"
        fi
    fi
    receipt=$blueprint/operations/$token
    jq -e --argjson i "$index" '.command // .commands[$i]' "$saved" >"$stage/command" || deny conflict
    if [ "$index" -lt "$attempted" ] && [ "$fresh" = false ]; then
        posting=false
    else
        if [ "$fresh" = false ] && [ "$mode" != resume ]; then
            deny "incomplete ($index/$total)"
        fi
        if [ "$index" -gt 0 ] || [ "$fresh" = false ]; then
            check_unused "$receipt"
            recheck
        fi
        if [ "$attempted" -le "$index" ]; then
            jq -e --argjson i "$index" 'select(.attempted==$i and .binding.until>now)|.attempted+=1' \
                "$saved" >"$stage/pending" || deny expired
            mv "$stage/pending" "$saved"
        fi
        posting=true
        code=$(curl -q --globoff --noproxy '*' --max-time 12 -sS --data-binary "@$stage/command" \
            -H 'Content-Type: application/json' -H "Origin: $site" -H "Idempotency-Key: $token" \
            -H "@$stage/browser.header" -H 'Accept: application/json' -o "$stage/posted" \
            -w '%{http_code}' "$blueprint") || deny pending
        [ "$code" = 200 ] || deny "commit/$code"
    fi
    get browser receipt "$receipt" 'type=="object"'
    if [ "$posting" = true ]; then
        jq -ne --stream --rawfile raw "$stage/posted" --slurpfile receipt "$stage/response" '
            ($raw|fromjson) as $v | [inputs]==[$v|tostream] and $v==$receipt[0]
        ' "$stage/posted" >/dev/null 2>&1 || deny receipt
    fi
    mv "$stage/response" "$stage/receipt"
    get browser readback "$blueprint" 'type=="object"'
    jq -e --slurpfile plan "$plan" --slurpfile command "$stage/command" --slurpfile receipt "$stage/receipt" '
        $plan[0].capture as $c | $command[0] as $op | $receipt[0] as $r
        | select($r.version==$c.version and $r.revision==$op.expectedRevision+1
            and ($r.instance|test("^[0-9a-f]{24}\\z")) and .revision>=$r.revision and .published==$c.version)
        | [.instances[]|select(.id==$r.instance)] as $items
        | select(($items|length)==1 and $items[0].version==$c.version and $items[0].record==$op.change.record)
        | [.views[]|select(.key==$c.view)] | select(length==1)
        | [.[0].rows[]|select(.id==$r.instance)] | select(length==1 and .[0].values==$op.change.record.values)
        | $r | {revision,version,instance}
    ' "$stage/response" >>"$stage/verified" 2>/dev/null || deny readback
    index=$((index+1))
done
jq -es --slurpfile saved "$saved" '
    if $saved[0].binding.capture.page then
        select(length==($saved[0].commands|length) and (unique_by(.instance)|length)==length)
        | {count:length,more:$saved[0].more,records:.}
        | if $saved[0].pages then .pages=$saved[0].pages else . end
    else .[0] end
' "$stage/verified" || deny readback
