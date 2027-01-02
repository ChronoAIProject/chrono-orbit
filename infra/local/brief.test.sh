#!/bin/sh
# Test the stream transport with a fake Codex binary. No external calls.
set -eu
umask 077
original_path=$PATH
unset ORBIT_CODEX_MODEL ORBIT_CODEX_EFFORT
program=$PWD/infra/local/brief.sh
mkdir -p .chrono-harness/state/brief
d=$(mktemp -d "$PWD/.chrono-harness/state/brief/test.XXXXXXXX")
trap 'rm -rf "$d"' EXIT
cd "$d"
mkdir bin
export ORBIT_BRIEF_DIR="$d" PATH="$d/bin:$PATH" ORBIT_HEADER_FILE=never-pass
cat > bin/codex <<'MOCK'
#!/bin/sh
set -eu
test -z "${ORBIT_HEADER_FILE:-}${ORBIT_BRIEF_DIR:-}"
case "$*" in
    "exec --ephemeral --no-read-memories --no-subagents --sandbox read-only "*"--disable shell_tool "*"--json -o "* ) ;;
    *) exit 44 ;;
esac
root=${0%/bin/codex}
case "$*" in
    *"--model gpt-6.2-sol --effort high "*|*"--model example --effort medium "*) ;;
    *) echo 'Unexpected model settings' >&2; exit 46 ;;
esac
echo run >> "$root/calls"
while [ "$1" != -o ]; do shift; done
cat > "$root/model-input"
if grep -Eq 'private|wsp_|wrk_|run_|mcp-config|unrelated' "$root/model-input"; then exit 45; fi
grep -q 'museum' "$root/model-input"
test ! -f "$root/interrupt" || exit 47
if grep -q 'add hours' "$root/model-input"; then
    grep -q 'draft one' "$root/model-input"
    echo 'draft two' > "$2"
else
    echo 'draft one' > "$2"
fi
if [ -f "$root/unexpected" ];then echo '{"type":"item.started","item":{"type":"command_execution"}}';fi
echo '{"type":"turn.completed","usage":{"input_tokens":131,"output_tokens":29}}'
MOCK
chmod +x bin/codex
cat > pin.json <<'PIN'
{"workspace_id":"wsp_01j00000000000000000000000","department_id":"dep_01j00000000000000000000001","id":"wrk_01j00000000000000000000002","status":"backlog","goal":"Draft a notice","acceptance_criteria":["Include the venue"],"input":{"fields":{"brief":"museum","synthetic":"true"},"step":"draft","version":3,"attempt":1},"extensions":{"orbit.chronoai.dev/dispatch":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}}
PIN
jq '{work_item:(. + {status:"working",run_id:"run_01j00000000000000000000003",fence:1,revisions_requested:0}),comments:["private"]}' pin.json > first
envelope() {
    jq -c '{type:"user",message:{role:"user",content:[{type:"text",text:("This is your work item.\n\n<others-327a>\n"+tojson+"\n</others-327a>\n\nA message for you.\n\n<others-327a>\nunrelated\n</others-327a>")}]}}' "$1"
}
send() {
    envelope "$1" | "$program" --mcp-config private
}
reject() {
    jq "$2" "$1" > bad
    if send bad > out 2> err; then exit 1; fi
    if grep -q '"result"' out; then exit 1; fi
}
reject first '.ask={"body":{"kind":"review"}}'
reject first '.work_item.workspace_id="wsp_01j00000000000000000000001"'
reject first '.work_item.goal="private"'
reject first '.work_item.input.fields.synthetic="false"'
reject first '.work_item.fence=2'
test ! -e calls
if envelope first | ORBIT_CODEX_EFFORT=unsupported "$program" --mcp-config private >out 2>err; then exit 1; fi
test ! -e 1
test ! -e calls
send first > original
test "$(cat 1/model)" = gpt-6.2-sol
test "$(cat 1/effort)" = high
send first > repeat
cmp original repeat
jq -se 'length==2 and .[0].isReplay and .[1].result=="draft one" and .[1].usage.output_tokens==29 and (.[1]|has("total_cost_usd")|not)' original >/dev/null
test "$(cat calls)" = run
jq '.work_item as $w|.earlier_runs=[{work_item_id:$w.id,id:$w.run_id,fence:1,state:"submitted",result:{summary:"draft one"}}]
|.work_item.run_id="run_01j00000000000000000000004"|.work_item.fence=2|.work_item.revisions_requested=1
|.asks=[{work_item_id:$w.id,state:"answered",body:{kind:"review",round:1,run_id:$w.run_id},answer:{kind:"review",verdict:"request_changes",feedback:"add hours"}}]' first > second
printf 'add hours' > feedback.txt
reject second '.earlier_runs[0].result.summary="wrong"'
reject second '.asks[0].answer.feedback="private"'
reject second '.asks[0].body.run_id="wrong"'
reject second '.asks[0].answer.verdict="approve"'
test "$(cat calls)" = run
envelope second | ORBIT_CODEX_MODEL=example ORBIT_CODEX_EFFORT=medium "$program" --mcp-config private > updated
test "$(cat 2/model)" = example
test "$(cat 2/effort)" = medium
send second > replayed
cmp updated replayed
test "$(cat 2/effort)" = medium
jq -se '.[1].result=="draft two"' updated >/dev/null
test "$(wc -l < calls)" -eq 2
for problem in interrupt unexpected; do
    mkdir "$problem-test"
    cp pin.json "$problem-test/"
    export ORBIT_BRIEF_DIR="$d/$problem-test"
    : > "$problem"
    if send first > out 2> err; then exit 1; fi
    rm "$problem"
    if send first > out 2> err; then exit 1; fi
    if grep -q '"result"' out; then exit 1; fi
done
test "$(wc -l < calls)" -eq 4
echo 'brief executor mock passed'

# One synthetic HECA turn. The provider never receives the trusted envelope.
turn=${program%/*}/heca-turn.sh
cat >bin/heca <<'MOCK'
#!/bin/sh
set -eu
root=${0%/bin/heca}
case "$1 $2" in
    'run --json')
        [ "$#" -eq 12 ] && [ "$3 $4 $5 $6 $7 $8 $9" = '--provider codex --worktree-id tree --name Ada --mode' ] || exit 8
        [ "${10} ${11} ${12}" = 'read-only --prompt selected' ] || exit 9
        echo create >> "$root/heca-calls"
        printf '{"agent_id":"child","project_id":"local","workspace_id":"desk","worktree_id":"tree","session_id":"session","mode":"read-only"}\n'
        ;;
    'agent wait')
        [ "$*" = 'agent wait child --state idle --timeout-ms 180000' ] || exit 10
        echo wait >> "$root/heca-calls"
        if [ -e limited ]; then
            rm limited
            echo 'error: rate limited: native wait interrupted' >&2
            exit 1
        fi
        if [ -e timeout ]; then echo '{"timed_out":true}'; exit; fi
        echo '{"timed_out":false,"agent":{"id":"child","worktree_id":"tree","provider_session_id":"invocation","mode":"read-only","metadata":{"name":"Ada","model":"example","heca.workspace_id":"desk"},"provider":"codex","total_input_tokens":121,"total_output_tokens":7,"total_cost_usd_cents":1,"created_at":1,"updated_at":6,"state":"idle","busy":false}}'
        ;;
    'agent logs')
        [ "$*" = 'agent logs child' ] || exit 11
        echo logs >> "$root/heca-calls"
        if [ -e log-limited ]; then
            rm log-limited
            echo 'error: rate limited: logs unavailable' >&2
            exit 1
        fi
        cat "$root/logs"
        ;;
    *) exit 12;;
esac
MOCK
chmod +x bin/heca
cat >logs <<'EVENTS'
{"total_count":4,"events":[
{"seq":4,"ts":5,"agent_id":"child","kind":"state_change","body":{"from":"running","to":"idle"}},
{"seq":3,"ts":4,"agent_id":"child","kind":"output","body":{"kind":"Text","text":"a response"}},
{"seq":2,"ts":3,"agent_id":"child","kind":"output","body":{"kind":"System","text":"private"}},
{"seq":1,"ts":2,"agent_id":"child","kind":"prompt","body":{"text":"selected"}}]}
EVENTS
printf '%s\n' '{"name":"Ada","project":"local","workspace":"desk","tree":"tree","run":"run_1","actor":"agt_1","prompt":"selected"}' >turn
try_turn(){ ORBIT_WORK_SYNTHETIC=1 sh "$turn" "$d/$1" < "$2"; }
try_turn accepted turn >receipt
jq -e '.text=="a response" and .usage=={input_tokens:121,output_tokens:7} and .hostCents==1 and .model=="example"' receipt >/dev/null
try_turn accepted turn >copy
cmp receipt copy
mv accepted/result.json first-result
try_turn accepted turn >resumed
cmp receipt resumed
test "$(wc -l <heca-calls)" -eq 3
if grep -q private accepted/events.json; then exit 1; fi
bad_turn(){
    if try_turn "$1" "$2" >wrong 2>diagnostic; then exit 1; fi
    test ! -s wrong
}
jq '.actor="agt_2"' turn >other
bad_turn accepted other
test "$(wc -l <heca-calls)" -eq 3
: > timeout
bad_turn stalled turn
rm timeout
bad_turn stalled turn
test "$(wc -l <heca-calls)" -eq 5
cp logs baseline
for change in '.events[1].body.kind="ToolUse"' '.events[3].body.text="foreign"' '.events[1].agent_id="other"' '.total_count=5'; do
    jq "$change" baseline >logs
    bad_turn "test-$(wc -l <heca-calls | tr -d ' ')" turn
done
test "$(wc -l <heca-calls)" -eq 17
jq '.total_output_tokens=0' accepted/finish.json >broken
mv broken accepted/finish.json
bad_turn accepted turn
test "$(wc -l <heca-calls)" -eq 17
echo 'HECA single-turn mock passed'

# Ambiguous native evidence must not let an earlier success mask a failure.
cp baseline logs
try_turn evidence turn >valid
for record in spawn finish events; do
    cp "evidence/$record.json" original-record
    echo '{"state":"failed"}' >>"evidence/$record.json"
    bad_turn evidence turn
    mv original-record "evidence/$record.json"
done
for mutation in 'del(.total_input_tokens)' '.provider_session_id=""' '.worktree_id="other"' '.updated_at="now"' '.updated_at=4' '.total_cost_usd_cents=-1'; do
    cp evidence/finish.json original-record
    jq "$mutation" original-record >evidence/finish.json
    bad_turn evidence turn
    mv original-record evidence/finish.json
done
test "$(wc -l <heca-calls)" -eq 20
try_turn evidence turn >unchanged
cmp valid unchanged
echo 'HECA conflicting receipts rejected'

: >limited
try_turn finished-event turn >recovered 2>limit-diagnostic
cmp valid recovered
test "$(wc -l <heca-calls)" -eq 24
jq 'del(.events[0])' baseline >logs
: >limited
bad_turn no-event turn
test "$(wc -l <heca-calls)" -eq 27
echo 'HECA interrupted wait requires original completion event'

# A busy native gateway can reject the wait and the attempt to obtain
# its event log. Only the matching completion notice may resume collection.
cp baseline logs
notice(){
    ORBIT_WORK_SYNTHETIC=1 sh "$turn" "$d/$1" --finished "$2" <"$3"
}
refuse_notice(){
    if notice "$@" >wrong 2>diagnostic; then exit 1; fi
    test ! -s wrong
}
interrupt_both(){
    : >limited
    : >log-limited
    bad_turn "$1" turn
    test ! -f "$1/result.json"
}
: >heca-calls
interrupt_both busy
bad_turn busy turn
refuse_notice busy foreign turn
refuse_notice busy child other
test "$(wc -l <heca-calls)" -eq 3
notice busy child turn >restored
cmp valid restored
try_turn busy turn >copy
cmp copy restored
test "$(cat heca-calls)" = "$(printf 'create\nwait\nlogs\nlogs\nwait\n')"
refuse_notice absent child turn
refuse_notice stalled child turn
refuse_notice no-event child turn
test ! -d absent
test "$(wc -l <heca-calls)" -eq 5
for change in 'del(.events[0])' '.events[0].agent_id="foreign"' '.events[3].body.text="wrong"'; do
    : >heca-calls
    case_dir="bad-$(printf '%s' "$change" | tr -cd '[:lower:]')"
    interrupt_both "$case_dir"
    jq "$change" baseline >logs
    refuse_notice "$case_dir" child turn
    test ! -f "$case_dir/result.json"
    test "$(grep -c '^create$' heca-calls)" -eq 1
    cp baseline logs
done
: >heca-calls
: >log-limited
bad_turn log-only turn
notice log-only child turn >copy
cmp valid copy
test "$(cat heca-calls)" = "$(printf 'create\nwait\nlogs\nlogs\n')"
grep -q 'rate limited:' log-only/log.err
echo 'HECA native wait and log throttled together: original child only'

# Preserve the submitted spelling of the integer version. jq alone accepts
# both 2e0 and 2.0 as the same number, unlike the original source contract.
cat >bin/shasum <<'MOCK'
#!/bin/sh
test "$*" = "-a 256" || exit 1
cat >/dev/null
printf '%064d  -\n' 0
MOCK
cat >bin/codex <<'MOCK'
#!/bin/sh
set -eu
while [ "$1" != -o ]; do shift; done
cat >/dev/null
cp "${2%/1/answer}/answer" "$2"
printf '%s\n' '{"type":"turn.completed","usage":{"input_tokens":1,"output_tokens":1}}'
MOCK
chmod +x bin/shasum bin/codex
agent=agt_01j00000000000000000000007
runtime=rtm_01j00000000000000000000008
jq --arg agent "$agent" --arg runtime "$runtime" '
    .input.fields={_work:({role:"role",purpose:.goal,acceptance:.acceptance_criteria[0],
      run:("b"*24),workflow:.input.version,tools:[],budgetMinor:1,skill:"extract",skillVersion:"v1",
      source:{id:("a"*24),version:2,values:{text:"source"}},
      output:{object:"note",fields:[{key:"body",label:"Body",required:true,fieldType:{kind:"text"}}]}}|tojson)}
    | .execution={role:"role",skill:"extract",skillVersion:"v1",skillDigest:("0"*64),agentId:$agent,runtimeId:$runtime}
' pin.json >trusted
jq '{work_item:(. + {assignee:{type:"department",id:.department_id},status:"working",
    run_id:"run_01j00000000000000000000003",fence:1,revisions_requested:0})}' trusted >selected
for version in 2 2.0 2e0; do
    path="$d/version-$version"
    mkdir "$path"
    cp trusted "$path/pin.json"
    printf '%s\n' '{"body":"Extract","responsibilities":"Report","skill":"extract","skillVersion":"v1","role":"role"}' >"$path/skill.json"
    printf '{"values":{"body":"2e0 and \\"2.0\\""},"source":{"id":"aaaaaaaaaaaaaaaaaaaaaaaa","fields":["text"],"version":%s}}\n' "$version" >"$path/answer"
    # The slot does not exist until the adapter takes the work.
    code=0
    envelope selected | ORBIT_BRIEF_DIR="$path" ORBIT_WORK_SYNTHETIC=1 "$program" \
        "--orbit-agent=$agent" "--orbit-runtime=$runtime" >out 2>err || code=$?
    if [ "$version" = 2 ]; then
        test "$code" -eq 0
        jq -se '.[1].type=="result" and (.[1].result|fromjson|.source.version)==2' out >/dev/null
    else
        test "$code" -eq 2
        grep -q 'Invalid structured result' err
        test ! -e "$path/1/result.json"
    fi
done
echo 'Exact source version required'

cd "${program%/infra/local/brief.sh}"
PATH=$original_path sh infra/local/employee-read.test.sh
