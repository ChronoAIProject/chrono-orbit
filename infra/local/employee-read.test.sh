#!/bin/sh
# Only synthetic receipts. No external commands contact a service.
set -eu
umask 077
mkdir -p .chrono-harness/state/brief
d=$(mktemp -d "$PWD/.chrono-harness/state/brief/read.XXXXXXXX")
trap 'rm -rf -- "$d"' EXIT
mkdir "$d/bin"
export PATH="$d/bin:$PATH" ORBIT_READ_DIR="$d" ORBIT_WORK_SYNTHETIC=1 APP_DEV_PORT_BASE=22400
cat >"$d/bin/shasum" <<'MOCK'
#!/bin/sh
set -eu
test "$*" = '-a 256'
input=$(cat)
case "$input" in
    *GUILD-SYNTHETIC-KEY*) echo "first  -";;
    *READ-SYNTHETIC-KEY*) echo "second  -";;
    *) exit 1;;
esac
MOCK
cat >"$d/bin/curl" <<'MOCK'
#!/bin/sh
set -eu
[ "$1 $2 $3 $4 $5 $6 $7" = "-q --globoff --noproxy * --max-time 12 -sS" ]
shift 7
budget=
if [ "$1" = --max-filesize ]; then budget=$2; shift 2; fi
dir=$ORBIT_READ_DIR
operation_key() {
    base=$(jq -r .capture.key "$dir/binding.json")
    if [ -f "$dir/batch" ]; then
        case "$1" in "$base"|"${base}_2") ;; *) exit 1;; esac
    else
        test "$1" = "$base"
    fi
}
if [ "$1" = --data-binary ]; then
    test "$3 $4 $5 $6 $7" = '-H Content-Type: application/json -H Origin: http://localhost:22404 -H'
    token=${8#Idempotency-Key: }
    test "$8" = "Idempotency-Key: $token"
    operation_key "$token"
    command_file=${2#@}
    shift 8
fi
test "$1" = -H && test "$3 $4 $5 $7 $8" = '-H Accept: application/json -o -w %{http_code}'
header=$(cat "${2#@}")
out=$6
if [ "$9" = --config ]; then
    test "$#" = 10 && test -s "$dir/sent" && test -f "$dir/next" || exit 1
    test "$(wc -l <"${10}")" -eq 1
    url=$(jq -Rer 'select(startswith("url = "))|.[6:]|fromjson' "${10}")
else
    test "$#" = 9
    url=$9
fi
case "$url" in
    http://localhost:22406/v1/workspaces/*) test "$header" = 'Authorization: Bearer GUILD-SYNTHETIC-KEY';;
    http://localhost:22404/api/v1/companies/*) test "$header" = "X-Orbit-Subject: $(jq -r .subject "$dir/binding.json")
Cookie: chrono-session=SESSION";;
    http://localhost:22405/api/v1/proxy/s/sample/resources/selected\?_nyxid_via=*)
        test "$header" = 'Authorization: Bearer READ-SYNTHETIC-KEY'
        connection=$(jq -r .request.connection "$dir/binding.json")
        expected="http://localhost:22405/api/v1/proxy/s/sample/resources/selected?_nyxid_via=$connection"
        if [ -f "$dir/source" ] || [ "$FAULT" = bounded ] || [ "$FAULT" = oversized ]; then
          if [ ! -f "$dir/source" ]; then test "$budget" = 128; fi
          expected="$expected&fields.title=id%2Cname&limit=5&term=%E5%91%A8%20%26%20%3F%23%2B%25"
        fi
        input="$dir/source"
        if [ -f "$dir/next" ] && [ -s "$dir/sent" ]; then
            expected="$expected&cursor=next%26limit%3D100%23%3F%2B%25"
            input="$dir/next"
        fi
        test "$url" = "$expected" || exit 1
        echo sent >>"$dir/sent"
        if [ -f "$dir/source" ]; then
            test "$budget" = 4096
            cp "$input" "$out"
            printf 200;exit
        fi
        if [ "$FAULT" = oversized ]; then printf '{"partial":' >"$out"; exit 63; fi
        echo '{"data":"delivered"}' >"$out";printf 200;exit;;
    http://localhost:22405/api/v1/*) test "$header" = 'Authorization: Bearer OPERATOR';;
    *) exit 1;;
esac
case "$url" in
    */blueprint/operations/*)
        operation_key "${url##*/}"
        if [ -f "$dir/batch" ]; then
            if [ ! -f "$dir/receipt-${url##*/}" ]; then printf 404;exit;fi
            cp "$dir/receipt-${url##*/}" "$out";printf 200;exit
        fi
        if [ ! -f "$dir/receipt" ]; then printf 404;exit;fi
        cp "$dir/receipt" "$out";printf 200;exit;;
    */blueprint)
        if [ -n "${command_file:-}" ]; then
            if [ -f "$dir/batch" ]; then
                test ! -f "$dir/receipt-$token"
                echo "$token" >>"$dir/writes"
                jq -e --slurpfile op "$command_file" --arg token "$token" '
                    $op[0] as $c | select($c.expectedRevision==.revision and $c.change.version==8 and $c.change.kind=="create")
                    | ($token|endswith("_2")) as $second
                    | ($second or $token=="skip_first") as $other
                    | select($c.change.record=={object:"entry",links:[],values:({
                        title:(if $other then "乙" else "甲" end),origin:(if $other then "18" else "17" end),
                        kind:(if $other then "attachment" else "root" end),when:$c.change.record.values.when,
                        status:$c.change.record.values.status} +
                        (if $token|IN("edge","skip_first","first_seen") then {created:"2027-01-01T00:00:00Z"} else {} end))})
                    | .revision+=1 | .instances+=[{id:((if $second then "c" else "b" end)*24),version:8,record:$c.change.record}]
                    | .views[0].rows+=[{id:.instances[-1].id,values:$c.change.record.values}]
                ' "$dir/workspace" >"$dir/saved"
                mv "$dir/saved" "$dir/workspace"
                jq '{instance:.instances[-1].id,version:8,revision}' "$dir/workspace" >"$dir/receipt-$token"
                if [ "$FAULT" = cut ] && { [ "$token" = "cut" ] || [ "$token" = "delayed" ]; };then exit 52;fi
                cp "$dir/receipt-$token" "$out"
                printf 200;exit
            fi
            echo write >>"$dir/writes"
            jq -e --arg fault "$FAULT" '.expectedRevision==12 and .change.kind=="create" and .change.version==8
                and .change.record=={object:"entry",links:(if $fault=="member" then
                       [{edge:"basis",target:("a"*24)},{edge:"chosen",target:("c"*24)}]
                    elif $fault=="linked" then [{edge:"basis",target:("a"*24)}] else [] end),
                    values:{title:"本文",origin:("编号 7 · "+.change.record.values.when),when:.change.record.values.when}}
                and (.change.record.values.when|fromdateiso8601)<=now' "$command_file" >/dev/null
            jq -n '{instance:("b"*24),version:8,revision:13}' >"$dir/receipt"
            jq --slurpfile op "$command_file" '.revision=13|.instances+=[{id:("b"*24),version:8,record:$op[0].change.record}]
                |.views[0].rows=[{id:.instances[-1].id,values:.instances[-1].record.values}]' "$dir/workspace" >"$dir/saved"
            mv "$dir/saved" "$dir/workspace"
            if [ "$FAULT" = disconnect ];then exit 52;fi
            cp "$dir/receipt" "$out"
        else
            if [ "$FAULT" = republished ] && [ -s "$dir/sent" ]; then
                jq '.published=9' "$dir/workspace" >"$out"; printf 200;exit
            fi
            cp "$dir/workspace" "$out"
        fi
        printf 200;exit;;
    */agents/*)
        if [ -f "$dir/seen" ];then step=last;else step=first;fi
        touch "$dir/seen";;
    */members\?limit=200) step=member;;
    */workspaces/*/departments/*/target\?version=3) step=target;;
    */departments/research) step=roster;;
    */workspaces/*) step=workspace;;
    */users/me) step=principal;;
    */companies/*/services/*) step=connection;;
    */keys) echo provision >>"$dir/sent"; exit 1;;
    */keys/*) test "${url##*/}" = "$(jq -r .request.connection "$dir/binding.json")" || exit 1; step=links;;
    */services/*) step=service;;
    */operations) step=operation;;
    */api-keys/*) step=key;;
    *) exit 1;;
esac
if [ "$step" = principal ] && [ "$FAULT" = duplicate ];then
    jq -r '.subject|"{\"id\":\""+.+"\",\"is_active\":false,\"is_active\":true}"' "$dir/binding.json" >"$out"
    printf 200;exit
fi
if [ "$step" = target ] && [ "$FAULT" = suspended ];then echo '{}' >"$out"; printf 409;exit;fi
if [ "$step" = target ] && [ "$FAULT" = revoked ] && [ -s "$dir/sent" ];then printf 403;exit;fi
if [ "$step" = target ] && [ "$FAULT" = revoke_second ] && [ -s "$dir/writes" ];then printf 403;exit;fi
if [ "$step" = last ] && [ "$FAULT" = unavailable ]; then exit 28; fi
jq -e --arg step "$step" --arg fault "$FAULT" '
  . as $p|.request as $r|
  if $step=="first" or $step=="last" then
    {id:$r.agent,runtime_id:$p.runtime,state:"active",owner:{type:"member",id:$p.member},
     enabled:($step!="last" or $fault!="disabled"),takes_work:true,calls_by_itself:true,scopes:["work_perform"],
     key_ids:[$p.executionKey],keys:[{id:$p.executionKey,since:(if $fault=="relinked" then "2026-04-01T00:00:00Z" else $p.executionStatus.since end),state:(if $fault=="unused" then "unused" else "works" end)}]}
    | if $fault=="other" then del(.keys,.key_ids) elif $fault=="conflict" then .switched_off={reason:"admin"}
      elif $fault=="refused" then .keys[0].reason="ended" else . end
  elif $step=="workspace" then {stopped:(if $fault=="stopped" then {} else null end),state:"active",id:$r.workspace,owner:{type:"organization",id:(if $fault=="tenant" then "foreign" else $r.organization end)}}
  elif $step=="member" then {next_cursor:(if $fault=="partial" then "more" else null end),items:[{effective_role:(if $fault=="unknown" then null else "owner" end),active:($fault!="left"),id:$p.member,subject:$p.subject}]}
  elif $step=="principal" then {id:$p.subject,is_active:true}
  elif $step=="connection" then {issuer:$p.issuer,subject:$p.subject,organizationId:$r.organization,serviceId:$r.connection,slug:$p.slug}
  elif $step=="links" then {id:(if $fault=="wronglink" then $r.endpoint else $r.connection end),connected:($fault!="unlinked"),is_active:true,status:"active",source:"catalog",catalog_service_id:$p.catalog,
    slug:$p.slug,credential_source:{type:"org",org_id:$r.organization,allowed:($fault!="withdrawn")}}
  elif $step=="service" then {id:$p.catalog,slug:$p.slug,is_active:true,base_url:(if $fault=="moved" then "http://localhost:1" else $p.baseUrl end)}
  elif $step=="key" then {id:$p.businessKey,purpose:"general",scheduled_write_enabled:($fault=="scheduled"),credential_source:{type:"org",role:"admin",org_id:$r.organization,allowed:true},scopes:"proxy",
    is_active:true,allowed_service_ids:[$r.connection],allow_all_nodes:false,allowed_node_ids:[],allow_all_services:false,allow_auto_connected_services:false,
    expires_at:(if $fault=="expired" then "2001-01-01T00:00:00Z" else ((now+120)|todateiso8601) end)}
  elif $step=="operation" then [{service_id:$r.connection,service_slug:$p.slug,revision:1,all_operations:($fault=="broad"),
    rules:[],inputs:{},endpoint_ids:[$r.endpoint],operations:[{endpoint_id:$r.endpoint,method:"GET",path:$p.template,read_only:true,changes_existing:false}]}]
  elif $step=="roster" then {issuer:$p.issuer,subject:$p.subject,organizationId:$r.organization,workspaceId:$r.workspace,node:$p.node,
    revision:2,version:3,mappedVersion:3,departmentId:$p.department,state:"matched",ready:true,differences:[],members:[{type:"agent",id:$r.agent}]}
  elif $step=="target" then {revision:(if $fault=="remapped" then 4 else 2 end),departmentId:$p.department}
  else error("unhandled") end' "$dir/binding.json" >"$out"
printf 200
MOCK
cat >"$d/bin/sleep" <<'MOCK'
#!/bin/sh
test "$#" = 1 && test "$1" = 20 || exit 1
echo gap >>"$ORBIT_READ_DIR/spacing"
MOCK
chmod +x "$d/bin/curl" "$d/bin/shasum" "$d/bin/sleep"
jq -n '
  def key($i): "00000000-0000-4000-8000-00000000000"+($i|tostring);
  def guild($s): $s+"_"+("0"*26);
  {subject:key(1),issuer:"http://localhost:22405",template:"/resources/{id}",baseUrl:"http://localhost:9988",
   executionKey:key(2),executionStatus:{id:key(2),state:"works",since:"2025-04-01T00:00:00Z"},businessKey:key(3),catalog:key(4),executionDigest:"first",businessDigest:"second",
   approvedAt:now,chart:3,mapping:2,node:"research",grant:1,until:(now+300),slug:"sample",
   runtime:guild("rtm"),department:guild("dep"),member:guild("mem"),
   request:{agent:guild("agt"),workspace:guild("wsp"),organization:key(5),endpoint:key(6),
            method:"GET",path:"/resources/selected",connection:key(7)}}' >"$d/binding.json"
jq '{id:.executionKey,full_key:"GUILD-SYNTHETIC-KEY"}' "$d/binding.json" >"$d/execution.json"
jq '{id:.businessKey,full_key:"READ-SYNTHETIC-KEY"}' "$d/binding.json" >"$d/business.json"
jq '{user_id:.subject,access_token:"OPERATOR"}' "$d/binding.json" >"$d/operator.json"
echo '{"cookies":[{"name":"chrono-session","domain":"localhost","httpOnly":true,"value":"SESSION"}]}' >"$d/browser.json"
jq '.request' "$d/binding.json" >"$d/request"
send_read() {
    rm -f "$d/seen"
    FAULT=$1 sh infra/local/employee-read.sh <"$2" >"$d/out" 2>"$d/err"
}
send_read success "$d/request" || { cat "$d/err"; exit 1; }
jq -e '.=={data:"delivered"}' "$d/out" >/dev/null
test "$(cat "$d/sent")" = sent
reject_read() {
    if send_read "$1" "$2"; then exit 1; fi
    test ! -s "$d/out"
    grep -q "^Read refused at $3" "$d/err"
    test "$(cat "$d/sent")" = sent
}
for pair in unused:employee relinked:employee other:employee disabled:employee unavailable:employee tenant:workspace left:member \
        duplicate:principal conflict:employee refused:employee stopped:workspace partial:member unknown:member scheduled:key \
        withdrawn:organization wronglink:organization unlinked:organization moved:service expired:key broad:operation remapped:target suspended:target; do
    reject_read "${pair%:*}" "$d/request" "${pair#*:}"
done
for change in '.method="POST"' '.path="/resources/../other"' '.connection=.endpoint' '.actor="someone"'; do
    jq "$change" "$d/request" >"$d/other"
    reject_read changed "$d/other" selector
done
cat "$d/request" "$d/request" >"$d/other"
reject_read duplicate "$d/other" selector
cp "$d/binding.json" "$d/policy"
jq 'del(.approvedAt)' "$d/policy" >"$d/binding.json"
reject_read unapproved "$d/request" selector
jq '.executionStatus.state="unused"' "$d/policy" >"$d/binding.json"
reject_read unverified "$d/request" activation
test ! -e "$d/seen"
mv "$d/policy" "$d/binding.json"
cp "$d/binding.json" "$d/original"
jq '.maxBytes=128 | .request.query={term:"周 & ?#+%",limit:"5","fields.title":"id,name"}' "$d/original" >"$d/binding.json"
jq '.request' "$d/binding.json" >"$d/page"
reject_read changed "$d/request" selector
for change in '.query.limit="50"' '.query.term="new"' '.query.next="missing"' 'del(.query["fields.title"])'; do
    jq "$change" "$d/page" >"$d/other"
    reject_read changed "$d/other" selector
done
jq -c '.query.limit="5"' "$d/page" | sed 's/"limit":"5"/"limit":"99","limit":"5"/' >"$d/other"
reject_read duplicate "$d/other" selector
for invalid in 'null' '{}' '["term"]' '{"limit":5}' '{"limit":""}' '{"term":"bad\nline"}' \
    '{"x&y":"selection"}' '{"_nyxid_via":"wrong"}' '{"%5Fnyxid_via":"wrong"}' '{"next":{"value":"page"}}'; do
    jq --argjson invalid "$invalid" '.request.query=$invalid' "$d/original" >"$d/binding.json"
    jq '.request' "$d/binding.json" >"$d/other"
    reject_read invalid "$d/other" selector
done
for budget in 'null' 0 -1 '"128"' 1.2; do
    jq --argjson budget "$budget" '.maxBytes=$budget' "$d/original" >"$d/binding.json"
    reject_read invalid "$d/request" selector
done
mv "$d/original" "$d/binding.json"
jq '.full_key="GUILD-SYNTHETIC-KEY"' "$d/business.json" >"$d/switched"
mv "$d/switched" "$d/business.json"
reject_read swapped "$d/request" business
jq --slurpfile page "$d/page" '.request=$page[0]' "$d/binding.json" >"$d/approved"
mv "$d/approved" "$d/binding.json"
reject_read missing_limit "$d/page" selector
jq '.maxBytes=128' "$d/binding.json" >"$d/approved"
mv "$d/approved" "$d/binding.json"
jq '{id:.businessKey,full_key:"READ-SYNTHETIC-KEY"}' "$d/binding.json" >"$d/business.json"
send_read bounded "$d/page" || { cat "$d/err"; exit 1; }
jq -e '.=={data:"delivered"}' "$d/out" >/dev/null
test "$(wc -l <"$d/sent")" -eq 2
if send_read oversized "$d/page"; then exit 1; fi
test ! -s "$d/out"
grep -q '^Read refused at proxy$' "$d/err"
test "$(wc -l <"$d/sent")" -eq 3
echo 'Employee read mock passed: scoped plain and bounded reads, no forwarding on stale identity, denied access or changed parameters'

# This binding permits one projection into the current view. The input is
# still just the approved read selector, with no destination or expressions.
record() {
    FAULT=$1 sh infra/local/employee-read.sh --record <"$d/page" >"$d/out" 2>"$d/err"
}
refuse_record() {
    if record "$1"; then exit 1;fi
    test ! -s "$d/out"
    grep -q "^Read refused at $2" "$d/err" || { cat "$d/err"; exit 1; }
}
refuse_record invalid capture
jq '.maxBytes=4096 | .capture={key:"snapshot-1",version:8,view:"selected",rows:["items"],
    match:[{path:["id"],equals:7},{path:["owner"],equals:"mine"}],
    fields:{title:[{path:["parts",0,"title"]}],origin:[{literal:"编号 "},{path:["id"]},{literal:" · "},{observedAt:true}],when:[{observedAt:true}]}}' "$d/binding.json" >"$d/approved"
jq -n '{revision:12,published:8,versions:[{revision:8,draft:7,definition:{
    views:[{key:"selected",object:"entry",columns:["title","origin","when"]}],
    objects:[{key:"entry",fields:[{key:"title",required:true,fieldType:{kind:"text"}},
       {key:"origin",required:true,fieldType:{kind:"text"}},{key:"when",required:true,fieldType:{kind:"dateTime"}},
       {key:"private",required:false,fieldType:{kind:"text"}}]}]}}],
    instances:[],views:[{key:"selected",rows:[]}]}' >"$d/workspace"
echo '{"items":[{"id":7,"owner":"mine","parts":[{"title":"本文"}],"private":"never-export"},{"id":7,"owner":"other"}]}' >"$d/rows"
cp "$d/rows" "$d/source"
: >"$d/sent"
for bad in '.view="missing"' '.version=7' '.fields.private=[{path:["private"]}]' 'del(.fields.title)' ; do
    jq ".capture|=($bad)" "$d/approved" >"$d/binding.json"
    refuse_record invalid destination
done
for bad in '.match=[]' '.fields.title=[{path:[-1]}]' '.rows=".items"' '.key="../bad"' '.fields.title=[{expr:"."}]'; do
    jq ".capture|=($bad)" "$d/approved" >"$d/binding.json"
    refuse_record invalid capture
done
test ! -s "$d/sent"
cp "$d/approved" "$d/binding.json"
if send_read invalid "$d/page"; then exit 1; fi
test ! -s "$d/out"
grep -q '^Read refused at mode' "$d/err"
mkdir "$d/record-snapshot-1.json.lock"
refuse_record invalid busy
rmdir "$d/record-snapshot-1.json.lock"
echo '{}' >"$d/receipt"
refuse_record invalid lookup/200
rm "$d/receipt"
test ! -s "$d/sent"
for bad in '.items=[]' '.items+=[.items[0]]' 'del(.items[0].parts)' '.items[0].parts[0].title={}' '.items[0].id="7"'; do
    jq "$bad" "$d/rows" >"$d/source"
    refuse_record invalid projection
done
cp "$d/rows" "$d/source"
cp "$d/workspace" "$d/before"
: >"$d/sent"
refuse_record revoked target
test ! -s "$d/writes"
: >"$d/sent"
refuse_record disconnect pending
record recovered || { cat "$d/err"; exit 1; }
jq -e '.=={instance:("b"*24),version:8,revision:13}' "$d/out" >/dev/null
jq '.capture.fields.title=[{literal:"replaced"}]' "$d/approved" >"$d/binding.json"
refuse_record invalid conflict
cp "$d/approved" "$d/binding.json"
jq '.views[0].rows[0].values.title="changed"' "$d/workspace" >"$d/mismatch"
mv "$d/mismatch" "$d/workspace"
refuse_record invalid readback
rm "$d/receipt"
refuse_record invalid receipt
test "$(cat "$d/sent")" = sent
test "$(cat "$d/writes")" = write
if grep -q 'never-export' "$d/record-snapshot-1.json"; then exit 1;fi
cp "$d/before" "$d/workspace"
jq '.capture.key="snapshot-2"' "$d/approved" >"$d/binding.json"
record normal || { cat "$d/err"; exit 1; }
jq -e '.=={instance:("b"*24),version:8,revision:13}' "$d/out" >/dev/null
test "$(wc -l <"$d/sent")" -eq 2
test "$(wc -l <"$d/writes")" -eq 2
echo 'Employee capture passed: scoped fields, exact match, reauthorization, disconnect, readback, no resubmission'

# The source of a relationship is the private binding, never the selector or returned row.
rm "$d/receipt"
jq '.capture.key="snapshot-3" | .capture.links=[{edge:"basis",target:("a"*24),view:"sets",state:"open"}]' "$d/approved" >"$d/linked"
jq '.templates={paused:[]} | .versions[0].definition |= (
        .edges=[{key:"basis",from:"entry",to:"set",maxTargets:1}] |
        .objects+=[{key:"set",states:[{key:"open"}]}] |
        .views+=[{key:"sets",object:"set",columns:["label"]}]) |
    .instances=[{id:("a"*24),version:8,state:"open",record:{object:"set",values:{label:"A"}}}] |
    .views+=[{key:"sets",rows:[{id:("a"*24),state:"open",values:{label:"A"}}]}]' "$d/before" >"$d/with-set"
cp "$d/with-set" "$d/workspace"
for bad in 'null' '[]' '.+.' '.[0].target="not-a-record"' '.[0].extra="field"'; do
    jq ".capture.links|=($bad)" "$d/linked" >"$d/binding.json"
    refuse_record invalid capture
done
cp "$d/linked" "$d/binding.json"
for paused in '.templates.paused=[.instances[0].id]' 'del(.templates.paused)' '.templates.paused="unknown"'; do
    jq "$paused" "$d/with-set" >"$d/workspace"
    if record linked; then
        echo "Unexpected capture despite unavailable target: $paused" >&2
        wc -l "$d/sent" "$d/writes" >&2
        exit 1
    fi
    grep -q '^Read refused at destination' "$d/err" || { cat "$d/err"; exit 1; }
    test ! -s "$d/out"
    test "$(wc -l <"$d/sent")" -eq 2
    test "$(wc -l <"$d/writes")" -eq 2
done
for bad in '.instances=[]' '.instances[0].version=7' '.instances[0].state="closed"' '.instances+=.instances' \
           '.views[1].rows=[]' '.views[1].rows[0].state="closed"' '.views[1].rows[0].values.label="B"' \
           '.versions[0].definition.edges[0].from="set"' '.versions[0].definition.edges[0].to="entry"' \
           '.versions[0].definition.edges[0].maxTargets=0' '.versions[0].definition.edges+=.versions[0].definition.edges'; do
    jq "$bad" "$d/with-set" >"$d/workspace"
    refuse_record invalid destination
done
jq '.capture.links+=[(.capture.links[0] | .target=("d"*24))]' "$d/linked" >"$d/binding.json"
jq '.instances+=[(.instances[0]|.id=("d"*24))] |
    .views[1].rows+=[(.views[1].rows[0]|.id=("d"*24))]' "$d/with-set" >"$d/workspace"
refuse_record invalid destination
cp "$d/linked" "$d/binding.json"
test "$(wc -l <"$d/sent")" -eq 2
test "$(wc -l <"$d/writes")" -eq 2
jq '.templates.paused=[("f"*24)]' "$d/with-set" >"$d/workspace"
record linked || { cat "$d/err"; exit 1; }
record recovered || { cat "$d/err"; exit 1; }
jq '.capture.links[0].target=("c"*24)' "$d/linked" >"$d/binding.json"
refuse_record invalid conflict
cp "$d/linked" "$d/binding.json"
jq '.instances[-1].record.links=[]' "$d/workspace" >"$d/without-link"
mv "$d/without-link" "$d/workspace"
refuse_record invalid readback
test "$(wc -l <"$d/sent")" -eq 3
test "$(wc -l <"$d/writes")" -eq 3
echo 'Approved links passed: target, scope, projection, state, stale version, replay, missing link'

# A portable relationship specifies a view and required state. Only the
# target company's binding supplies the actual record identity.
rm "$d/receipt"
jq '.capture.key="bound-link" | .read={key:"extract",service:"library",operation:"lookup"}' "$d/linked" >"$d/attach"
jq '.versions[0].definition |= (.roles=["research"] | .reads=[{
    key:"extract",label:"Extract",service:"library",operation:"lookup",role:"research",
    view:"selected",fields:["when","title","origin"],choices:[],limit:1,
    links:[{edge:"basis",view:"sets",state:"open"}]}])' "$d/with-set" >"$d/linked-rule"
cp "$d/attach" "$d/binding.json"
for bad in 'del(.links)' '.links=[]' '.links+=.links' '.links[0].state="closed"' \
    '.links[0].edge="other"' '.links[0].view="private"' '.links[0].target=("a"*24)'; do
    jq ".versions[0].definition.reads[0]|=($bad)" "$d/linked-rule" >"$d/workspace"
    refuse_record invalid destination
done
cp "$d/linked-rule" "$d/workspace"
jq 'del(.capture.links)' "$d/attach" >"$d/binding.json"
if record invalid; then echo 'Missing declared association still committed' >&2; exit 1; fi
grep -q '^Read refused at destination' "$d/err" || { cat "$d/err"; exit 1; }
test "$(wc -l <"$d/sent")" -eq 3 && test "$(wc -l <"$d/writes")" -eq 3 || exit 1
cp "$d/attach" "$d/binding.json"
record linked || { cat "$d/err"; exit 1; }
record recovered || { cat "$d/err"; exit 1; }
test "$(wc -l <"$d/sent")" -eq 4 && test "$(wc -l <"$d/writes")" -eq 4 || exit 1
echo 'Published relationship: mandatory local target and exact edge, state and view. Replayed once.'

# One response row must identify the selected member of this very set.
# The same projected text on a different item cannot substitute for it.
rm "$d/receipt"
jq '.versions[0].definition |= (
    .edges+=[{key:"chosen",from:"entry",to:"sample",maxTargets:1},
             {key:"includes",from:"set",to:"sample",maxTargets:8}] |
    .objects+=[{key:"sample",states:[{key:"visible"}],fields:[
       {key:"code",fieldType:{kind:"text"}},{key:"excerpt",fieldType:{kind:"text"}}]}] |
    .views+=[{key:"samples",object:"sample",columns:["code","excerpt"]}] |
    .reads[0].links+=[{edge:"chosen",view:"samples",state:"visible",
        memberOf:{group:"basis",edge:"includes",fields:["code","excerpt"]}}]) |
    .instances[0].record.links=[{edge:"includes",target:("c"*24)}] |
    .instances+=[{id:("c"*24),version:8,state:"visible",record:{object:"sample",values:{code:"mine-7",excerpt:"本文"}}}] |
    .views+=[{key:"samples",rows:[{id:("c"*24),state:"visible",values:.instances[-1].record.values}]}]' "$d/linked-rule" >"$d/member-rule"
jq '.capture.key="one-member" | .capture.match+=[{path:["parts",0,"title"],equals:"本文"}] |
    .capture.links+=[{edge:"chosen",view:"samples",state:"visible",target:("c"*24),
      compare:{code:[{path:["owner"]},{literal:"-"},{path:["id"]}],excerpt:[{path:["parts",0,"title"]}]}}]' "$d/attach" >"$d/one-member"
cp "$d/one-member" "$d/binding.json"
for bad in '.instances[0].record.links=[]' '.instances[0].record.links[0].target=("d"*24)' \
    '.instances[0].record.links+=.instances[0].record.links' '.instances[0].record.links[0].edge="other"' \
    '.instances[1].record.values.code="mine-8"|.views[2].rows[0].values.code="mine-8"' \
    '.templates.paused=[("c"*24)]' '.views[2].rows[0].values.excerpt="other"' \
    '.versions[0].definition.views[2].columns=["code"]' '.versions[0].definition.edges[-1].to="set"' \
    '.versions[0].definition.reads[0].limit=2' 'del(.versions[0].definition.reads[0].links[1].memberOf)'; do
    jq "$bad" "$d/member-rule" >"$d/workspace"
    refuse_record invalid destination
done
cp "$d/member-rule" "$d/workspace"
for bad in 'del(.links[1].compare)' 'del(.links[1].compare.code)' '.links[1].compare.code=[{path:["other"]}]' \
           '.match[0].equals=8' '.match+=.match' '.match+=[{path:["other"],equals:1}]'; do
    jq ".capture|=($bad)" "$d/one-member" >"$d/binding.json"
    refuse_record invalid destination
done
for bad in '.code=[{literal:"mine-7"}]' '.excerpt=[{observedAt:true}]' '.code=[{path:[]}]' '.code=[{eval:"7"}]'; do
    jq ".capture.links[1].compare|=($bad)" "$d/one-member" >"$d/binding.json"
    refuse_record invalid capture
done
test "$(wc -l <"$d/sent")" -eq 4 && test "$(wc -l <"$d/writes")" -eq 4 || exit 1
cp "$d/one-member" "$d/binding.json"
jq '.items[0].id=8' "$d/rows" >"$d/source"
refuse_record invalid projection
test "$(wc -l <"$d/sent")" -eq 5 && test "$(wc -l <"$d/writes")" -eq 4 || exit 1
cp "$d/rows" "$d/source"
record member || { cat "$d/err"; exit 1; }
record recovered || { cat "$d/err"; exit 1; }
test "$(wc -l <"$d/sent")" -eq 6 && test "$(wc -l <"$d/writes")" -eq 5 || exit 1
echo 'One member passed: set, exact visible facts, wrong item, no silent substitution, original receipt.'

# A direct lookup returns one object. Never reinterpret a list or an
# error-bearing response as a successful lookup, even on a matching ID.
rm "$d/receipt"
cp "$d/member-rule" "$d/workspace"
jq '.capture.key="direct" | .capture.single={errors:["warnings"],
    ranked:{field:"links",kind:"tag",id:"ref",format:"digits",order:["first","second"]},
    variants:[{when:{path:["links",0,"tag"],equals:"first"},fields:{title:.capture.fields.title}}]}
    | del(.capture.fields.title)' "$d/one-member" >"$d/direct"
jq '{items:(.items[0]+{links:[{tag:"second",ref:"9"},{tag:"first",ref:"8"}]}),warnings:[]}' "$d/rows" >"$d/item"
: >"$d/sent"
: >"$d/writes"
cp "$d/direct" "$d/binding.json"
cp "$d/item" "$d/source"
record member || { cat "$d/err"; exit 1; }
record recovered || { cat "$d/err"; exit 1; }
test "$(cat "$d/sent")" = sent && test "$(cat "$d/writes")" = write || exit 1
if grep -q 'never-export' "$d/record-direct.json"; then exit 1;fi
rm "$d/receipt"
cp "$d/member-rule" "$d/workspace"
: >"$d/sent"
: >"$d/writes"
for bad in 'del(.single.errors)' '.single.errors=[]' '.single.errors=.rows' '.single.limit=2' \
           '.single.variants[0].fields.title=[{more:"partial",end:"done"}]' '.page={}' '.single=null'; do
    jq ".capture|=(.key=\"reject-item\"|$bad)" "$d/direct" >"$d/binding.json"
    refuse_record invalid capture
done
test ! -s "$d/sent"
jq '.capture.key="reject-item"' "$d/direct" >"$d/binding.json"
for bad in '.items=[.items]' '.items=null' 'del(.items)' '.items.owner="other"' '.items.id=8' \
           '.warnings=[{code:404}]' '.warnings=null' '.items.links=[]' '.items.links+=.items.links'; do
    jq "$bad" "$d/item" >"$d/source"
    refuse_record invalid projection
done
test ! -s "$d/writes" && test ! -e "$d/record-reject-item.json" || exit 1
jq 'del(.warnings)' "$d/item" >"$d/source"
record member || { cat "$d/err"; exit 1; }
test "$(cat "$d/writes")" = write
echo 'Direct object: one lookup, scoped projections, variants, errors, mismatched identity and replay passed'

# One owner has two different entries on the same page. Both must originate
# from a single request. No raw page, cursor or unselected fields are saved.
touch "$d/batch"
jq '.versions[0].definition |= (
    .views[0].columns+=["kind","status"] |
    .objects[0].fields+=[{key:"kind",required:true,fieldType:{kind:"choice",options:["attachment","root"]}},
                         {key:"status",required:true,fieldType:{kind:"choice",options:["partial","bounded"]}}])' "$d/before" >"$d/empty"
jq '.capture={key:"two",version:8,view:"selected",rows:["items"],match:[{path:["owner"],equals:"mine"}],
    fields:{title:[{path:["label"]}],origin:[{path:["id"]}],when:[{observedAt:true}],status:[{more:"partial",end:"bounded"}]},
    page:{identity:"origin",stable:["title","kind"],count:["header","size"],next:["header","next"],errors:["warnings"],limit:2,
      variants:[{when:{path:["parent"],absent:true},fields:{kind:[{literal:"root"}]}},
                {when:{path:["parent","type"],equals:"related"},fields:{kind:[{literal:"attachment"}]}}]}}' "$d/approved" >"$d/mapping"
echo '{"items":[{"owner":"mine","label":"甲","id":17,"extra":"never-export"},{"id":18,"owner":"mine","label":"乙","parent":{"type":"related"}}],"header":{"size":2,"next":"no-auto-fetch"}}' >"$d/two"
page_fixture() {
    jq --arg key "$1" '.capture.key=$key' "$d/mapping" >"$d/binding.json"
    cp "$d/two" "$d/source"
    cp "$d/empty" "$d/workspace"
    : >"$d/sent"
    : >"$d/writes"
}
page_fixture restricted
jq '.versions[0].definition.reads=[]' "$d/empty" >"$d/workspace"
if record normal; then
    echo "Disabled collection still reached source and created records" >&2
    wc -l "$d/sent" "$d/writes" >&2
    exit 1
fi
grep -q '^Read refused at destination' "$d/err"
jq '.read={key:"observations",service:"archive",operation:"list_entries"}' "$d/binding.json" >"$d/bound"
cp "$d/bound" "$d/binding.json"
refuse_record denied destination
cp "$d/empty" "$d/workspace"
refuse_record denied destination
jq '.versions[0].definition |= (.roles=["research"] | .reads=[{
    key:"observations",label:"Collect",service:"archive",operation:"list_entries",role:"research",
    view:"selected",fields:["origin","kind","when","title","status"],limit:2,
    choices:[{field:"kind",options:["root","attachment"]}]}])' "$d/empty" >"$d/declared"
for bad in '.role="sales"' '.key="other"' '.operation="other"' '.service="other"' '.limit=1' \
    '.view="other"' '.fields|=.[1:]' '.choices[0].options=["attachment"]' '.fields+=["extra"]'; do
    jq ".versions[0].definition.reads[0]|=($bad)" "$d/declared" >"$d/workspace"
    refuse_record denied destination
done
jq '.versions[0].definition.reads+=.versions[0].definition.reads' "$d/declared" >"$d/workspace"
refuse_record denied destination
cp "$d/declared" "$d/workspace"
for bad in 'del(.read)' '.read=null' '.read.extra="unused"' '.read.operation="other"' \
    '.capture.page.variants[1].fields.kind=[{path:["kind"]}]'; do
    jq "$bad" "$d/bound" >"$d/binding.json"
    refuse_record denied destination
done
test ! -s "$d/sent" && test ! -s "$d/writes" || exit 1
cp "$d/bound" "$d/binding.json"
refuse_record republished publication
test "$(cat "$d/sent")" = sent && test ! -s "$d/writes" || exit 1
record normal || { cat "$d/err"; exit 1; }
record recovered || { cat "$d/err"; exit 1; }
test "$(wc -l <"$d/sent")" -eq 2 && test "$(wc -l <"$d/writes")" -eq 2 || exit 1
echo 'Published reads: disabled, missing, mismatched, out of scope and changed publication refused. Bound replay passed'
rm "$d/spacing"
page_fixture two
test ! -e "$d/spacing"
record normal || { cat "$d/err"; exit 1; }
jq -e '.=={count:2,more:true,records:[{instance:("b"*24),version:8,revision:13},{instance:("c"*24),version:8,revision:14}]}' "$d/out" >/dev/null
jq -e '[.views[0].rows[].values.when]|length==2 and (unique|length)==1' "$d/workspace" >/dev/null
jq -e 'all(.views[0].rows[]; .values.status=="partial")' "$d/workspace" >/dev/null
if grep -Eq 'never-export|no-auto-fetch' "$d/record-two.json";then exit 1;fi
record recovered
test "$(cat "$d/sent")" = sent && test "$(cat "$d/writes")" = "$(printf 'two\ntwo_2')" || exit 1
test "$(cat "$d/spacing")" = gap
echo 'Bound page passed: two projections, one time, one read, original receipts, no cursor follow-up'
resume_page() {
    FAULT=$1 sh infra/local/employee-read.sh --resume <"$d/page" >"$d/out" 2>"$d/err"
}
page_fixture invalid
cp "$d/binding.json" "$d/invalid"
if resume_page early; then exit 1; fi
grep -q '^Read refused at mode' "$d/err"
for bad in '.limit=65' '.limit=1.5' '.identity="absent"' '.stable+=.stable' '.next=[]' \
           '.variants[0].fields.title=[{literal:"override"}]' '.variants[0].when.absent=false'; do
    jq ".capture.page|=($bad)" "$d/invalid" >"$d/binding.json"
    refuse_record bad capture
done
for bad in '.variants[1].fields.private=[{path:["extra"]}]' 'del(.variants[0].fields.kind)|.variants[0].fields.other=[{literal:"extra"}]' '.stable+=["private"]'; do
    jq ".capture.page|=($bad)" "$d/invalid" >"$d/binding.json"
    refuse_record bad destination
done
test ! -s "$d/sent"
page_fixture malformed
for bad in '.items[1].id=17' '.items[1].owner="another"' '.items[1].parent=null' \
           '.items[1].parent.type="other"' 'del(.items[1].label)' '.header.size=1' '.header.next=false' \
           '.items+=[.items[0]]|.header.size=3' '.warnings=[{}]' 'del(.header.size)' 'del(.items)'; do
    jq "$bad" "$d/two" >"$d/source"
    refuse_record bad projection
done
cp "$d/two" "$d/source"
jq '.views[0].rows=[{id:("f"*24),values:{origin:"18",title:"different"}}]' "$d/empty" >"$d/workspace"
refuse_record changed projection
test ! -s "$d/writes"
test ! -e "$d/record-malformed.json"
echo 'Bad page stopped before writes: ownership, identity, count, missing values, variant, drift, scope'
page_fixture zero
echo '{"items":[],"header":{"size":0}}' >"$d/source"
record normal
jq -e '.=={count:0,more:false,records:[]}' "$d/out" >/dev/null
record recovered
test ! -s "$d/writes" && test "$(cat "$d/sent")" = sent || exit 1
page_fixture cut
jq 'del(.header.next)' "$d/two" >"$d/source"
refuse_record cut pending
grep -q '^Verified 0/2 rows' "$d/err"
refuse_record replay incomplete
grep -q '^Verified 1/2 rows' "$d/err"
test "$(cat "$d/writes")" = cut
mv "$d/receipt-cut" "$d/late"
if resume_page premature; then exit 1;fi
grep -q '^Read refused at receipt/404' "$d/err"
mv "$d/late" "$d/receipt-cut"
test "$(cat "$d/writes")" = cut
echo '{}' >"$d/source"
resume_page continued || { cat "$d/err";exit 1; }
jq -e '.count==2 and .more==false' "$d/out" >/dev/null
jq -e 'all(.views[0].rows[]; .values.status=="bounded")' "$d/workspace" >/dev/null
record recovered
test "$(cat "$d/sent")" = sent && test "$(cat "$d/writes")" = "$(printf 'cut\ncut_2')" || exit 1
page_fixture scoped
refuse_record revoke_second target
grep -q '^Verified 1/2 rows' "$d/err"
test "$(wc -l <"$d/spacing")" -eq 3
test "$(cat "$d/writes")" = scoped
jq '.capture.page.limit=3' "$d/binding.json" >"$d/edited"
mv "$d/edited" "$d/binding.json"
if resume_page changed;then exit 1;fi
grep -q '^Read refused at conflict' "$d/err"
test "$(cat "$d/sent")" = sent && test "$(cat "$d/writes")" = scoped || exit 1
echo 'Empty page, interrupted first commit, read-only recovery, explicit continuation, revocation and drift passed'

# Only an explicit private opt-in permits another GET. The selector and
# approved request remain unchanged. A cursor is one encoded value.
follow_fixture() {
    page_fixture "$1"
    jq '.capture.page.follow={parameter:"cursor",pages:2}' "$d/binding.json" >"$d/follow"
    cp "$d/follow" "$d/binding.json"
    jq '.items=[.items[0]]|.header={size:1,next:"next&limit=100#?+%"}' "$d/two" >"$d/source"
    jq '.items=[.items[1]]|.header={size:1}' "$d/two" >"$d/next"
}
follow_fixture sweep
record normal || { cat "$d/err"; exit 1; }
jq -e '.count==2 and .more==false and (.records|map(.revision))==[13,14]
    and (.pages|map([.count,.more]))==[[1,true],[1,false]]
    and all(.pages[]; (.at|fromdateiso8601)<=now)' "$d/out" >/dev/null
jq -e --slurpfile proof "$d/out" '(.views[0].rows|map(.values.when))==($proof[0].pages|map(.at))
    and (.views[0].rows|map(.values.status))==["partial","bounded"]' "$d/workspace" >/dev/null
cp "$d/out" "$d/confirmed"
record recovered
cmp "$d/confirmed" "$d/out"
test "$(wc -l <"$d/sent")" -eq 2 && test "$(wc -l <"$d/writes")" -eq 2 || exit 1
if grep -Eq 'never-export|next&limit' "$d/record-sweep.json" "$d/out";then exit 1;fi
echo 'Two pages passed: encoded cursor, distinct projections and receipt-only recovery'
follow_fixture refused
for bad in '.parameter="limit"' '.parameter="_nyxid_via"' '.parameter="next&other"' '.pages=1' '.pages=65' '.pages=1.5' '.extra=1'; do
    jq ".capture.page.follow|=($bad)" "$d/follow" >"$d/binding.json"
    refuse_record invalid capture
done
test ! -s "$d/sent"
cp "$d/follow" "$d/binding.json"
refuse_record revoked target
test "$(wc -l <"$d/sent")" -eq 1 && test ! -s "$d/writes" || exit 1
for bad in '.items[0].id=17' '.items[0].owner="other"' '.warnings=["missing"]' '.header.size=0' \
    '.header.next="next&limit=100#?+%"' '.header.next="broken\nvalue"' 'del(.items[0].label)'; do
    follow_fixture badnext
    jq "$bad" "$d/next" >"$d/bad"
    mv "$d/bad" "$d/next"
    refuse_record faulty projection
    test "$(wc -l <"$d/sent")" -eq 2 && test ! -s "$d/writes" && test ! -e "$d/record-badnext.json" || exit 1
done
follow_fixture capped
jq '.header.next="not-authorized"' "$d/next" >"$d/more"
mv "$d/more" "$d/next"
record normal || { cat "$d/err"; exit 1; }
jq -e '.count==2 and .more and (.pages|length)==2' "$d/out" >/dev/null
test "$(wc -l <"$d/sent")" -eq 2
follow_fixture bound
jq '.capture.page.limit=1' "$d/follow" >"$d/binding.json"
record normal || { cat "$d/err"; exit 1; }
jq -e '.count==1 and .more and (.pages|length)==1' "$d/out" >/dev/null
test "$(wc -l <"$d/sent")" -eq 1
echo 'Revocation, invalid requests, cross-page faults and page or total limits passed'
follow_fixture delayed
refuse_record cut pending
test "$(cat "$d/writes")" = delayed
jq -e '.attempted==1 and (.pages|length)==2 and (.commands|length)==2 and (has("cursors")|not)' \
    "$d/record-delayed.json" >/dev/null
refuse_record replay incomplete
echo '{}' >"$d/source"
echo '{}' >"$d/next"
resume_page continued || { cat "$d/err"; exit 1; }
jq -e '.count==2 and (.pages|map(.count))==[1,1] and .more==false' "$d/out" >/dev/null
test "$(wc -l <"$d/sent")" -eq 2 && test "$(cat "$d/writes")" = "$(printf 'delayed\ndelayed_2')" || exit 1
follow_fixture overrun
jq '.capture.page.limit=2' "$d/follow" >"$d/binding.json"
jq '.items+=[(.items[0]|.id=19)] |.header.size=2' "$d/next" >"$d/more"
mv "$d/more" "$d/next"
refuse_record invalid projection
test ! -s "$d/writes" && test "$(wc -l <"$d/sent")" -eq 2 || exit 1
follow_fixture empty_end
echo '{"items":[],"header":{"size":0}}' >"$d/next"
record normal || { cat "$d/err"; exit 1; }
jq -e '.count==1 and (.pages|map(.count))==[1,0] and .more==false' "$d/out" >/dev/null
test "$(wc -l <"$d/sent")" -eq 2 && test "$(cat "$d/writes")" = empty_end || exit 1
echo 'Multiple-page recovery, cumulative limit overflow and empty final response passed'

# Freeze only the projection clock. Keep live key validity checks separate.
export JQ_EXE
JQ_EXE=$(command -v jq)
cat >"$d/bin/jq" <<'MOCK'
#!/bin/sh
if [ "${9:-}" = batch ] && [ "$#" = 12 ]; then
    exec "$JQ_EXE" "$1" "$2" "$3" "$4" "$5" "$6" "$7" "$8" "$9" "${10}" \
        "def now: (\"2027-01-02T00:00:00Z\"|fromdateiso8601); ${11}" "${12}"
fi
exec "$JQ_EXE" "$@"
MOCK
chmod +x "$d/bin/jq"
cadence_fixture() {
    follow_fixture "$1"
    jq '.capture.fields.created=[{path:["created"]}]
      | .capture.page.stable+=["created"]
      | .capture.page.sampling={at:"when",created:"created",minGapSeconds:120,repeatBeforeSeconds:172800,futureSeconds:30}' \
      "$d/follow" >"$d/binding.json"
    jq '.versions[0].definition |= (.views[0].columns+=["created"] |
       .objects[0].fields+=[{key:"created",required:true,fieldType:{kind:"dateTime"}}])
       | .views[0].rows=[{id:("e"*24),values:{origin:"17",title:"甲",when:"2027-01-01T23:58:00Z"}},
           {id:("f"*24),values:{origin:"18",title:"乙",when:"2027-01-02T01:58:00.000000001+02:00"}}]
       | .instances=[.views[0].rows[]|{id,version:8,record:{object:"entry",values,links:[]}}]
       | .templates={paused:[]}' "$d/empty" >"$d/history"
    cp "$d/history" "$d/workspace"
    for file in source next;do
        jq '.items[0].created="2027-01-01T00:00:00Z"' "$d/$file" >"$d/dated"
        mv "$d/dated" "$d/$file"
    done
}
cadence_fixture edge
record normal || { cat "$d/err"; exit 1; }
jq -e '.count==1 and .records[0].revision==13 and
   (.pages|map([.count,.recent,.aged,.at]))==[[1,0,0,"2027-01-02T00:00:00Z"],[0,1,0,"2027-01-02T00:00:00Z"]]' "$d/out" >/dev/null
cp "$d/out" "$d/confirmed"
record recovered
cmp "$d/out" "$d/confirmed"
test "$(cat "$d/writes")" = edge && test "$(wc -l <"$d/sent")" -eq 2 || exit 1
echo 'Sampling clock: exact interval, subsecond offset, mixed pages and original receipts passed'
cadence_fixture skip_first
jq '.views[0].rows[0].values.when="2027-01-01T23:59:59Z" |
    .views[0].rows[1].values.when="2027-01-01T23:57:59Z" |
    .instances[0].record.values=.views[0].rows[0].values |
    .instances[1].record.values=.views[0].rows[1].values' "$d/history" >"$d/workspace"
record normal || { cat "$d/err"; exit 1; }
jq -e '.count==1 and (.pages|map([.count,.recent]))==[[0,1],[1,0]] and .records[0].revision==13' "$d/out" >/dev/null
test "$(cat "$d/writes")" = skip_first
cadence_fixture expired_window
jq '.items[0].created="2026-12-30T23:59:59.999999999Z"' "$d/source" >"$d/dates"
mv "$d/dates" "$d/source"
record normal || { cat "$d/err"; exit 1; }
jq -e '.count==0 and .more and (.pages|length)==1 and .pages[0].aged==1 and .pages[0].pastWindow' "$d/out" >/dev/null
test ! -s "$d/writes" && test "$(wc -l <"$d/sent")" -eq 1 || exit 1
cadence_fixture inclusive
jq '.items[0].created="2026-12-31T00:00:00Z"' "$d/source" >"$d/dates"
mv "$d/dates" "$d/source"
record normal || { cat "$d/err"; exit 1; }
jq -e '.count==0 and (.pages|length)==2 and .pages[0].aged==1 and (.pages[0].pastWindow|not) and .pages[1].recent==1' "$d/out" >/dev/null
test ! -s "$d/writes" && test "$(wc -l <"$d/sent")" -eq 2 || exit 1
record recovered
test "$(wc -l <"$d/sent")" -eq 2
echo 'Skipped first row, repeat cutoff, page stop and zero-write replay passed'
cadence_fixture first_seen
jq '.instances=[] | .views[0].rows=[]' "$d/history" >"$d/workspace"
jq '.capture.page.sampling.repeatBeforeSeconds=60' "$d/binding.json" >"$d/edited"
mv "$d/edited" "$d/binding.json"
record normal || { cat "$d/err"; exit 1; }
jq -e '.count==1 and .more and .pages[0].pastWindow and .pages[0].aged==0' "$d/out" >/dev/null
cadence_fixture revoked_history
jq '.templates.paused=[.instances[1].id]' "$d/history" >"$d/workspace"
refuse_record denied projection
test ! -s "$d/writes"
cadence_fixture premature
jq '.items[0].created="2027-01-02T00:00:30.001Z"' "$d/source" >"$d/edited"
mv "$d/edited" "$d/source"
refuse_record denied projection
test ! -s "$d/writes"
cadence_fixture duplicate_skip
jq '.items[0].id=17' "$d/next" >"$d/edited"
mv "$d/edited" "$d/next"
jq '.capture.page.sampling.minGapSeconds=500' "$d/binding.json" >"$d/edited"
mv "$d/edited" "$d/binding.json"
refuse_record denied projection
test ! -s "$d/writes" && test "$(wc -l <"$d/sent")" -eq 2 || exit 1
cadence_fixture check_history
for bad in '.instances[0].record.values.when="contradiction"' '.views[0].rows=[]' '.instances+=.instances' \
    'del(.versions[0].definition.views[0].columns[-1])' '.versions[0].definition.objects[0].fields[-1].fieldType.kind="text"';do
    jq "$bad" "$d/history" >"$d/workspace"
    refuse_record invalid destination
done
cp "$d/binding.json" "$d/fixed"
cp "$d/history" "$d/workspace"
jq '.capture.page.sampling.created="title"' "$d/fixed" >"$d/binding.json"
refuse_record invalid destination
for bad in '.created="unknown"' '.at="origin"' '.minGapSeconds=-1' '.futureSeconds=0.5' '.repeatBeforeSeconds=0' '.extra=1';do
    jq ".capture.page.sampling|=($bad)" "$d/fixed" >"$d/binding.json"
    refuse_record invalid capture
done
test ! -s "$d/sent" && test ! -s "$d/writes" || exit 1
echo 'First observation, future, duplicate skipped ID, suspended source, partial history and invalid policy passed'

# A multi-valued array must have the same primary member in either order.
# These checks use read-only projections with a repeat window to prevent
# writes until all the expected stable columns match the original receipt.
ranked_fixture() {
    cadence_fixture "$1"
    jq '.capture.page.ranked={field:"parts",kind:"tag",id:"ref",format:"digits",order:["first","second"]}
      | .capture.page.variants=[{when:{path:["parts",0,"tag"],equals:"first"},
          fields:{kind:[{literal:"attachment"}],titleKey:[{path:["parts",0,"ref"]}],details:[{ranked:true}]}},
         {when:{path:["parts"],absent:true},fields:{kind:[{literal:"root"}]}}]
      | .capture.page.stable+=["titleKey","details"]
      | .capture.page.sampling.minGapSeconds=200' "$d/binding.json" >"$d/ranked"
    cp "$d/ranked" "$d/binding.json"
    jq '.versions[0].definition |= (.views[0].columns+=["titleKey","details"] |
          .objects[0].fields+=[{key:"titleKey",required:false,fieldType:{kind:"text"}},
                          {key:"details",required:false,fieldType:{kind:"text"}}])
        | .views[0].rows[0].values+={kind:"attachment",titleKey:"12",details:([["first","12"],["second","11"]]|tojson)}
        | .views[0].rows[1].values.kind="root"
        | .instances[0].record.values=.views[0].rows[0].values
        | .instances[1].record.values=.views[0].rows[1].values' "$d/history" >"$d/workspace"
    jq '.items[0].parts=[{tag:"second",ref:"11",extra:"hidden"},{tag:"first",ref:"12"}]' "$d/source" >"$d/parts"
    cp "$d/parts" "$d/source"
    jq '.items[0].parts=[]' "$d/next" >"$d/absent"
    mv "$d/absent" "$d/next"
}
ranked_fixture ordered
record normal || { cat "$d/err"; exit 1; }
jq -e '.count==0 and (.pages|length)==2 and all(.pages[];.recent==1)' "$d/out" >/dev/null
ranked_fixture reversed
jq '.items[0].parts|=reverse' "$d/parts" >"$d/source"
record normal || { cat "$d/err"; exit 1; }
test ! -s "$d/writes"
ranked_fixture bad_parts
for bad in '.parts[1].tag="second"' '.parts[0].tag="missing"' '.parts[1].ref="other"' \
           '.parts[0].ref="99"' '.parts=null' '.parts={}' 'del(.parts[0].ref)';do
    jq ".items[0]|=($bad)" "$d/parts" >"$d/source"
    : >"$d/sent"
    refuse_record invalid projection
    test ! -s "$d/writes"
done
for bad in '.order+=["first"]' '.order=[]' '.format="any"' '.id="tag"' '.extra=1';do
    jq ".capture.page.ranked|=($bad)" "$d/ranked" >"$d/binding.json"
    refuse_record invalid capture
done
jq 'del(.capture.page.ranked)' "$d/ranked" >"$d/binding.json"
refuse_record invalid capture
echo 'Ranked collection: explicit priority, full set, empty, malformed, duplicates and changed secondary passed'
