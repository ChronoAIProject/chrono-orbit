#!/bin/sh
# Executed only in the isolated Guild project created by guild-connect.
# Preserve the response even on denial. A network failure is never a denial.
recovery_call() {
    : "${work:?missing temporary directory}"
    label=$1 expected=$2 verb=$3 path=$4 operation=$5
    shift 5
    status=$(guild_exchange "$verb" "orbit-lease-$operation" "$path" "$@") || return
    printf '%s %s %s HTTP %s\n' "$verb" "$label" "$operation" "$status"
    mv "$work/body" "$receipts/$label.json" || return
    [ "$status" = "$expected" ]
}

# The first holder has stopped. Block on the next offer, not a wall-clock
# estimate of expiry. Closing the reader after this event ends the transfer.
next_offer() {
    while IFS= read -r line; do
        case $line in
            data:*) printf '%s\n' "${line#data:}"; return ;;
        esac
    done
    return 1
}

# curl can report a closed pipe (23) on the next keepalive after the reader
# took the offer. Neither a timeout nor a closed pipe alone proves delivery.
recovery_stream() {
    : "${guild:?missing Guild state}" "${board_url:?missing Board origin}"
    mkfifo "$work/offers" || return
    next_offer <"$work/offers" >"$receipts/reoffered.json" &
    reader=$!
    transfer=0 consumed=0
    guild_http -fsSN --max-time 100 -b "$guild/cookie" -H "Origin: $board_url" \
        "$board_url/v1/$root/events/stream?after=$cursor&work_item_id=$item&type=work_item.offered" \
        >"$work/offers" 2>"$receipts/stream.err" || transfer=$?
    wait "$reader" || consumed=$?
    printf 'stream exit %s reader exit %s\n' "$transfer" "$consumed"
    recovery_offer "$transfer" "$consumed"
}

recovery_offer() {
    case $1:$2 in
        0:0|23:0) ;;
        *) cat "$receipts/stream.err" >&2; return 1 ;;
    esac
    jq -e --arg item "$item" --arg after "$cursor" --arg old "$old" '
        .type=="work_item.offered" and .sequence>$after and .data.work_item.id==$item and
        .data.candidates==[{type:"agent",id:$old}]' "$receipts/reoffered.json" >/dev/null
}

recovery_claim() {
    slot=$1 who=$2
    recovery_call "$slot" 201 POST "$target/claim" "$slot" -H "Acting-As: $who" \
        --data '{"lease_seconds":30}' || return
    jq -e --arg agent "$who" --arg ticket "$item" '
        .run.work_item_id==$ticket and .run.holder=={type:"agent",id:$agent} and
        .run.state=="active" and .run.lease_expires_at!=null and .run.fence>0' \
        "$receipts/$slot.json" >/dev/null
}

recovery_submit() {
    holder=$(jq -er '.run.holder.id' "$receipts/$1.json") || return
    fence=$(jq -er '.run.fence' "$receipts/$1.json") || return
    run=$(jq -er '.run.id' "$receipts/$1.json") || return
    recovery_call "$2" "$3" POST "$root/runs/$run/submit" "submit-$1" \
        -H "Acting-As: $holder" -H "Fencing-Token: $fence" --data-binary "@$receipts/$1-result.json"
}

guild_recovery() {
    : "${clients:?missing local clients}"
    receipts="$guild/recovery"
    printf 'Guild recovery records in %s\n' "$receipts"
    wid=$(jq -er --slurpfile org "$clients/org-a.json" '
        select(.owner=={type:"organization",id:$org[0].id})|.id' "$guild/workspace.json")
    root=workspaces/$wid
    # A prior run may have written successfully without saving the response.
    # Never start it again, including after the server's replay window.
    if [ -d "$receipts" ]; then
        echo 'Checking saved recovery records only. Missing records require reconciliation.'
        item=$(jq -er '.id' "$receipts/created.json")
        target="$root/work-items/$item"
        recovery_reconcile
        return
    fi
    mkdir "$receipts" || return
    guild_board
    rid=$(jq -er --slurpfile me "$work/me" '.runtime |
        select(.visibility=="private" and .principal==$me[0].subject and .state=="active")|.id' "$guild/runtime.json")
    recovery_call initial 200 GET "$root/agents" initial
    jq -e '.items==[] and .next_cursor==null' "$receipts/initial.json" >/dev/null ||
        { echo 'This exercise requires a fresh Guild workspace without a running worker.' >&2; return 2; }
    for role in retiring replacement; do
        jq -n --arg role "$role" --slurpfile me "$work/me" \
            '{name:$role,owner:{type:"person",id:$me[0].subject}}' >"$work/agent"
        recovery_call "$role" 200 PUT "$root/runtimes/$rid/agents/$role" "$role" --data-binary "@$work/agent"
    done
    old=$(jq -er '.id' "$receipts/retiring.json")
    new=$(jq -er '.id' "$receipts/replacement.json")
    [ "$old" != "$new" ]
    jq -n --arg id "$old" '{assignee:{type:"agent",id:$id},title:"Local recovery",
        goal:"Calculate ORBIT_LOCAL_19_PLUS_23"}' >"$receipts/input.json"
    recovery_call created 201 POST "$root/work-items" create --data-binary "@$receipts/input.json"
    item=$(jq -er '.id' "$receipts/created.json")
    target="$root/work-items/$item"
    events="$root/events?work_item_id=$item"
    recovery_call offered 200 GET "$events" offered
    jq -e --arg id "$old" 'any(.items[]; .type=="work_item.offered" and
        .data.candidates==[{type:"agent",id:$id}])' "$receipts/offered.json" >/dev/null
    recovery_claim first "$old"
    recovery_call checkpoint 200 GET "$events" checkpoint
    cursor=$(jq -er 'select(.more==false)|.through' "$receipts/checkpoint.json")
    date -u +%FT%TZ >"$receipts/heartbeat-cut"
    recovery_stream

    recovery_call queued 200 GET "$target" queued
    revision=$(jq -er 'select(.status=="queued" and .attempts==1)|.revision' "$receipts/queued.json")
    jq -n --arg id "$new" '{assignee:{type:"agent",id:$id}}' >"$receipts/assignment.json"
    recovery_call reassigned 200 POST "$target/assign" assign -H "If-Match: \"$revision\"" \
        --data-binary "@$receipts/assignment.json"
    recovery_call next 200 GET "$events&after=$cursor" next
    jq -e --arg id "$new" 'any(.items[]; .type=="work_item.offered" and
        .data.candidates==[{type:"agent",id:$id}])' "$receipts/next.json" >/dev/null
    recovery_claim second "$new"
    printf '%s\n' '{"result":{"summary":"STALE"}}' >"$receipts/first-result.json"
    recovery_submit first refused 409
    jq -e '.code=="stale_fence" and .run_ended==true' "$receipts/refused.json" >/dev/null

    # Reuse the original operation key and input. A replay is not a second result.
    printf '{"result":{"summary":"ORBIT_LOCAL_SUM=%s"}}\n' "$((19+23))" >"$receipts/second-result.json"
    recovery_submit second accepted 200
    recovery_submit second replay 200
    recovery_call final 200 GET "$target" final
    recovery_call runs 200 GET "$target/runs" runs
    recovery_call history 200 GET "$target/history" history
    recovery_call recovered 200 GET "$events&after=$cursor" recovered
    recovery_reconcile
}

recovery_reconcile() (
    cd "$receipts" || exit
    jq -en --arg ticket "$item" --arg workspace "$wid" --slurpfile final final.json \
        --slurpfile denial refused.json --slurpfile old first.json --slurpfile new second.json \
        --slurpfile accepted accepted.json --slurpfile replay replay.json \
        --slurpfile runs runs.json --slurpfile history history.json --slurpfile gap recovered.json \
        --slurpfile offer reoffered.json --slurpfile cursor checkpoint.json '
        # Only getWorkItem counts comments. Spend can be hidden from the agent.
        def shared: del(.comment_count, .usage.spend_micros);
        def identity: {id,holder,fence};
        $old[0].run as $a | $new[0].run as $b | $final[0] |
        ($runs[0].items|sort_by(.fence)) as $log |
        ($cursor[0].items + $gap[0].items) as $events |
        [$events[]|select(.type=="work_item.moved")] as $moves |
        select(.id==$ticket and .workspace_id==$workspace and .status=="completed" and
            .result=={summary:"ORBIT_LOCAL_SUM=42"} and .fence==$b.fence and
            $denial[0].code=="stale_fence" and $denial[0].status==409 and $denial[0].run_ended==true and
            $accepted[0]==$replay[0] and shared==($accepted[0]|shared) and
            ($accepted[0].comment_count==null or $accepted[0].comment_count==.comment_count) and
            ($accepted[0].usage.spend_micros==null or $accepted[0].usage.spend_micros==.usage.spend_micros) and
            $runs[0].next_cursor==null and ($log|length)==2 and all($log[];.work_item_id==$ticket) and
            $a.fence==1 and $b.fence==2 and $a.id!=$b.id and $a.holder!=$b.holder and
            ($log|map(identity))==([$a,$b]|map(identity)) and
            $log[0].state=="expired" and $log[0].result==null and
            $log[1].state=="submitted" and $log[1].result==.result and
            .usage.runs_of_unknown_cost==2 and all($log[];.spend_source=="unknown") and
            $history[0].next_cursor==null and $cursor[0].more==false and $gap[0].more==false and
            all($events[];.workspaceid==$workspace and .subject==$ticket) and
            ($events|map(.sequence))==($events|map(.sequence)|unique) and
            $moves[0].sequence<=$cursor[0].through and $cursor[0].through<$moves[1].sequence and
            $moves[-1].sequence<=$gap[0].through and any($gap[0].items[];.==$offer[0]) and
            [$gap[0].items[]|select(.type=="work_item.offered")|.data.candidates]==[[$a.holder],[$b.holder]] and
            all($moves[];.data.work_item.id==$ticket) and
            [$moves[].data.cause]==["claim","lease_expired","reassign","claim","submit"] and
            [$moves[].data.run|select(.!=null)|identity]==([$a,$a,$b,$b]|map(identity)) and
            [$moves[]|[.sequence,.time,.data.from,.data.work_item.status,.data.cause,.data.run.id]]==
            [$history[0].items[]|select(.change.type=="moved")|
             [.sequence,.at,.change.from,.change.to,.change.cause,.run_id]] and
            [$history[0].items[]|select(.actor.type=="agent")|.actor]==[$a.holder,$b.holder,$b.holder] and
            $moves[-1].data.work_item.status==.status and $moves[-1].data.work_item.revision==.revision) |
        {id,key,status,result,unknownCost:.usage.runs_of_unknown_cost,
            runs:[$log[]|{id,fence,state,holder,started_at,ended_at}],
            after:$cursor[0].through,through:$gap[0].through,changes:[$moves[1:][].data.cause]}' \
        >"$work/reconciliation.json" || {
            rc=$?
            echo 'Guild receipts, runs, events or history do not reconcile. Preserve the original records.' >&2
            exit "$rc"
        }
    mv "$work/reconciliation.json" reconciliation.json || exit
    cat reconciliation.json
)
