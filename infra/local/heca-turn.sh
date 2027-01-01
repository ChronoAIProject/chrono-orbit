#!/bin/sh
# One explicitly selected, local synthetic turn. The caller owns the input
# projection, pinned placement, and one durable directory per Guild run/role.
# This adapter cannot submit work or approve it.
set -eu
umask 077
[ "${ORBIT_WORK_SYNTHETIC:-}" = 1 ] || exit 2
unset ORBIT_WORK_SYNTHETIC ORBIT_HEADER_FILE ORBIT_BRIEF_DIR
case "${1:-}" in /*) slot=$1 ;; *) exit 2;; esac
stage=$(mktemp -d "${slot%/*}/.turn.XXXXXXXX")
trap 'rm -f "$stage/input" "$stage/receipt" "$stage/log"; rmdir "$stage"' EXIT
cat >"$stage/input"
jq -ne --stream --rawfile raw "$stage/input" '
    def clean: type=="string" and test("\\S") and (index("\u0000")==null);
    ($raw|fromjson)
    | select([inputs]==[tostream] and keys==["actor","name","project","prompt","run","tree","workspace"])
    | select(all(.[];clean) and (.prompt|utf8bytelength<=60000)
        and ([.name,.tree]|all(test("^[^-\\r\\n][^\\r\\n]*$")))
        and (.prompt|endswith("\n")|not))' "$stage/input" >/dev/null
get(){ jq -er ".$1" "$stage/input"; }
check() {
    jq -ne --slurpfile request "$stage/input" --slurpfile spawn "$slot/spawn.json" \
        --slurpfile finish "$slot/finish.json" --slurpfile log "$slot/events.json" '
        def id: type=="string" and test("\\S");
        def count: type=="number" and .==floor and .>0 and .<=9007199254740991;
        select(all([$request,$spawn,$finish,$log][];length==1 and (.[0]|type=="object")))
        | $request[0] as $r | $spawn[0] as $s | $finish[0] as $f
        | $log[0].events as $events
        | select($s.project_id==$r.project and $s.workspace_id==$r.workspace and $s.worktree_id==$r.tree
            and $s.mode=="read-only" and ($s.agent_id|id) and ($s.session_id|id)
            and $f.id==$s.agent_id and $f.mode==$s.mode and $f.provider=="codex"
            and $f.worktree_id==$r.tree and $f.metadata["heca.workspace_id"]==$r.workspace
            and $f.metadata.name==$r.name and ($f.provider_session_id|id) and ($f.metadata.model|id)
            and $f.state=="idle" and $f.busy==false
            and ($f.total_input_tokens|count) and ($f.total_output_tokens|count))
        | select($log[0].total_count==4 and ($events|length)==4
            and ($events|map(.seq))==[1,2,3,4]
            and all($events[];.agent_id==$s.agent_id and (.ts|count))
            and ($events|map(.ts))==($events|map(.ts)|sort)
            and ($f.total_cost_usd_cents==null or $f.total_cost_usd_cents==0 or ($f.total_cost_usd_cents|count))
            and ($f.created_at|count) and ($f.updated_at|count) and $f.created_at<=$events[0].ts and $events[3].ts<=$f.updated_at
            and $events[0].kind=="prompt" and $events[0].body.text==$r.prompt
            and $events[1].kind=="output" and $events[1].body.kind=="System"
            and $events[2].kind=="output" and $events[2].body.kind=="Text" and ($events[2].body.text|id)
            and $events[3].kind=="state_change" and $events[3].body=={from:"running",to:"idle"})
        | {agent:$s.agent_id,session:$s.session_id,providerSession:$f.provider_session_id,
           model:$f.metadata.model,text:$events[2].body.text,
           usage:{input_tokens:$f.total_input_tokens,output_tokens:$f.total_output_tokens},
           hostCents:$f.total_cost_usd_cents}' >"$stage/receipt"
}
events() {
    if ! heca agent logs "$child" >"$stage/log" 2>"$slot/${1:-log}.err"; then
        cat "$slot/${1:-log}.err" >&2
        if [ "$#" = 0 ] && grep -q 'rate limited:' "$slot/log.err" && [ ! -s "$stage/log" ]; then
            printf '%s\n' "$child" >"$slot/throttled"
        fi
        exit 2
    fi
    jq -se 'select(length==1)|.[0]|{total_count,events:(.events|sort_by(.seq)|map(if .body.kind=="System" then .body={kind:"System"} else . end))}' "$stage/log" >"$slot/events.json"
}
terminal() {
    jq -e --arg child "$child" '.events[-1]|select(.agent_id==$child and .kind=="state_change" and .body=={from:"running",to:"idle"})' "$slot/events.json" >/dev/null
}
finish_turn() {
    heca agent wait "$child" --state idle --timeout-ms 180000 >"$slot/wait"
}
record_finish() {
    jq -se 'select(length==1)|.[0]|select(.timed_out==false)|.agent|{id,worktree_id,provider_session_id,mode,provider,
        metadata:(.metadata|{name,model,"heca.workspace_id"}),total_input_tokens,total_output_tokens,
        total_cost_usd_cents,created_at,updated_at,state,busy}' "$slot/wait" >"$slot/finish.json"
    rm "$slot/wait"
}
original_child() {
    jq -ser --slurpfile job "$stage/input" '
        select(length==1)|.[0]|select(.project_id==$job[0].project and .workspace_id==$job[0].workspace
            and .worktree_id==$job[0].tree and .mode=="read-only")
        | .agent_id | select(type=="string" and test("^[a-zA-Z0-9_-]+$"))' "$slot/spawn.json"
}
# A notification only authorizes looking up the exact original child. The
# terminal event and native usage still have to agree with the stored request.
if [ "$#" = 3 ] && [ "$2" = --finished ]; then
    [ ! -L "$slot" ] && [ -s "$slot/throttled" ] || exit 2
    cmp -s "$stage/input" "$slot/input.json" || exit 2
    child=$(original_child)
    [ "$3" = "$child" ] && [ "$child" = "$(cat "$slot/throttled")" ] || exit 2
    [ ! -e "$slot/events.json" ] && [ ! -e "$slot/result.json" ] || exit 2
    # Claim this collection once. Never poll or race another collector.
    mkdir "$slot/collect" || exit 2
    events collection
    terminal
    if [ ! -s "$slot/finish.json" ]; then
        finish_turn
        record_finish
    fi
elif [ "$#" != 1 ]; then
    exit 2
elif ! mkdir "$slot" 2>/dev/null; then
    # If we may already have invoked a model, never start a replacement.
    [ ! -L "$slot" ] && [ -s "$slot/finish.json" ] && [ -s "$slot/events.json" ] || exit 2
    cmp -s "$stage/input" "$slot/input.json" || exit 2
else
    cp "$stage/input" "$slot/input.json"
    heca run --json --provider codex --worktree-id "$(get tree)" --name "$(get name)" \
        --mode read-only --prompt "$(get prompt)" >"$slot/spawn.json"
    child=$(original_child)
    if ! finish_turn 2>"$slot/wait.err"; then
        cat "$slot/wait.err" >&2
        grep -q 'rate limited:' "$slot/wait.err" && [ ! -s "$slot/wait" ] || exit 2
        events
        terminal
        finish_turn
    fi
    record_finish
    [ -s "$slot/events.json" ] || events
fi
check
if [ -f "$slot/result.json" ]; then
    cmp -s "$stage/receipt" "$slot/result.json" || exit 2
else
    mv "$stage/receipt" "$slot/result.json"
fi
cat "$slot/result.json"
