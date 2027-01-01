#!/bin/sh
# Test the stream transport with a fake Codex binary. No external calls.
set -eu
umask 077
program=$PWD/infra/local/brief.sh
mkdir -p .chrono-harness/state/brief
d=$(mktemp -d "$PWD/.chrono-harness/state/brief/test.XXXXXXXX")
trap 'rm -rf "$d"' EXIT
cd "$d"
mkdir bin
export ORBIT_BRIEF_DIR=$d PATH="$d/bin:$PATH" ORBIT_HEADER_FILE=never-pass
cat > bin/codex <<'MOCK'
#!/bin/sh
set -eu
test -z "${ORBIT_HEADER_FILE:-}${ORBIT_BRIEF_DIR:-}"
case "$*" in
    "exec --ephemeral --no-read-memories --no-subagents --sandbox read-only "*"--disable shell_tool "*"--json -o "* ) ;;
    *) exit 44 ;;
esac
root=${0%/bin/codex}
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
    ! grep -q '"result"' out
}
reject first '.ask={"body":{"kind":"review"}}'
reject first '.work_item.workspace_id="wsp_01j00000000000000000000001"'
reject first '.work_item.goal="private"'
reject first '.work_item.input.fields.synthetic="false"'
reject first '.work_item.fence=2'
test ! -e calls
send first > original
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
send second > updated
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
    ! grep -q '"result"' out
done
test "$(wc -l < calls)" -eq 4
echo 'brief executor mock passed'
