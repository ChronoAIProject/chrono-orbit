#!/bin/sh
# Use the development sign-in only to seed an offline database. The restore
# commands are from the pinned production image, with no serving process.
mock_package() {
    case $1 in
        arm64) arch=arm64; digest=13d9466ba4084f19a9f872e032740dd2b8f04c261764d6f4d5121dfe812bf5f7 ;;
        amd64) arch=x86_64; digest=4fcb7a914dfe098419006c691792f51d62f0adc330f2d9184419c346b21257d4 ;;
        *) echo 'Guild practice requires a Linux arm64 or amd64 engine' >&2; return 2 ;;
    esac
    package="guild-mock-v1.0.0-linux-$arch"
}

# A browser credential or a real NyxID origin is never an input to this drill.
start_seed() {
    mkfifo "$scratch/ready"
    docker exec -e GUILD_MOCK_KEY -e GUILD_MONGODB_URL -e GUILD_MONGODB_DATABASE \
        -e GUILD_LISTEN=127.0.0.1:28280 -e GUILD_SEAL_TEXT=true "$node" \
        sh -ec 'echo $$ >/tmp/seed.pid; exec /tmp/guild mock' \
        >"$scratch/ready" 2>>"$report/seed.log" &
    seed_pid=$!
    IFS= read -r ready <"$scratch/ready"
    rm "$scratch/ready"
    [ "$ready" = 'Guild mock on http://127.0.0.1:28280' ]
}

stop_seed() {
    docker exec "$node" sh -ec 'p=$(cat /tmp/seed.pid); [ "$(readlink "/proc/$p/exe")" = /tmp/guild ]; kill -TERM "$p"'
    wait "$seed_pid"
    seed_pid=
}

fixture_call() {
    person=$1 method=$2 path=$3 receipt=$4
    shift 4
    docker run --rm --pull never --network "container:$node" --memory 64m --cpus 0.5 \
        --cap-drop ALL --read-only --user 65532:65532 --entrypoint curl "$http" \
        -q --noproxy '*' -fsS --max-time 20 -X "$method" \
        -H "Authorization: Bearer dev-person-$person" -H "Idempotency-Key: practice-$receipt" \
        -H 'Content-Type: application/json' -w '\n%{http_code}\n' "http://127.0.0.1:28280/v1/$path" "$@" >"$scratch/reply"
    status=$(tail -n 1 "$scratch/reply")
    printf '%s %s\n' "$receipt" "$status" >>"$report/status"
    sed '$d' "$scratch/reply" >"$report/$receipt.json"
    fixture_status "$method" "$status"
}

fixture_status() {
    case $1:$2 in
        DELETE:204|POST:201|PUT:200|GET:200) return 0 ;;
        *) return 1 ;;
    esac
}

guild_tool() {
    docker run --rm -i --pull never --platform linux/amd64 --network "container:$node" \
        --memory 384m --memory-swap 384m --cpus 1 \
        --cap-drop ALL --read-only -e GUILD_MONGODB_URL -e GUILD_MONGODB_DATABASE \
        -e GUILD_MASTER_KEYS "$guild_image" "$@"
}

seed_guild() {
    docker cp "$scratch/guild" "$node:/tmp/guild"
    start_seed
    fixture_call alice POST workspaces workspace \
        --data '{"name":"Recovery","key_prefix":"LAB","owner":{"type":"organization","id":"north"}}'
    ws=$(jq -er '.id|select(test("^wsp_[a-z0-9]+$"))' "$report/workspace.json")
    fixture_call alice PUT "workspaces/$ws/members/bob" member \
        --data '{"role":"member","display_name":"Bob Example"}'
    fixture_call root POST runtimes runtime --data \
        '{"name":"Exercise","delivery":{"type":"stream"},"visibility":"public","external_id":"offline"}'
    runtime=$(jq -er '.runtime.id | select(test("^rtm_[a-z0-9]+$"))' "$report/runtime.json")
    fixture_call alice PUT "workspaces/$ws/runtimes/$runtime" connection \
        --data '{"scopes":["agents_manage","work_perform"]}'
    fixture_call root PUT "workspaces/$ws/runtimes/$runtime/agents/author" employee \
        --data '{"name":"Author","owner":{"type":"workspace"},"takes_work":false}'
    author=$(jq -er '.id | select(test("^agt_[a-z0-9]+$"))' "$report/employee.json")
    fixture_call alice POST "workspaces/$ws/work-items" order \
        --data '{"title":"Reconcile the exercise","goal":"Match receipts"}'
    ticket=$(jq -er --arg w "$ws" 'select(.workspace_id==$w)|.id|select(test("^wrk_[a-z0-9]+$"))' "$report/order.json")
    fixture_call bob POST "workspaces/$ws/work-items" private \
        --data '{"title":"Bob Example","goal":"Test erasure"}'
    fixture_call alice GET "workspaces/$ws/events" cursor
    stop_seed
}

# The exported request can still be running. The synchronous apply command
# repeats it to completion even when the original service was lost mid-erasure.
record_erasure() {
    start_seed
    fixture_call alice DELETE "workspaces/$ws/members/bob" removed
    [ -z "$(cat "$report/removed.json")" ]
    fixture_call root POST admin/erasures request \
        --data "{\"workspace_id\":\"$ws\",\"member\":\"bob\",\"erase_text\":true}"
    fixture_call alice GET "workspaces/$ws/events" lost
    stop_seed
    guild_tool erasures export >"$report/list"
    jq -se --slurpfile req "$report/request.json" --arg w "$ws" '
        length==2 and .[1].erasures==1 and .[0].id==$req[0].id and
        .[0].workspace_id==$w and .[0].erase_text==true' "$report/list"
}

absent_member() {
    rc=0
    guild_tool show --kind members --key "$ws/bob" --by exercise >"$report/absent" 2>&1 || rc=$?
    printf '%s\n' "$rc" >"$report/absent.exit"
    [ "$rc" = 1 ] && grep -Fq 'there is no such document' "$report/absent"
}

check_guild() {
    # A failed transport or wrong master key must never count as a refusal.
    head -n 1 "$report/list" >"$scratch/partial"
    rc=0
    guild_tool erasures apply <"$scratch/partial" >"$report/refused" 2>&1 || rc=$?
    printf '%s\n' "$rc" >"$report/refused.exit"
    [ "$rc" = 1 ]
    grep -Fq 'the list does not end with the number of its erasures' "$report/refused"
    guild_tool show --kind members --key "$ws/bob" --by exercise >"$report/stale.json"
    jq -e '.member.display_name=="Bob Example"' "$report/stale.json"
    guild_tool erasures apply <"$report/list" >"$report/applied"
    grep -Fxq 'workspaces with raised event numbers: 1' "$report/applied"
    grep -Fxq 'erasures repeated: 1' "$report/applied"
    guild_tool show --kind kept --key "$ws" --by exercise >"$report/gap.json"
    jq -e --slurpfile at "$report/cursor.json" --slurpfile lost "$report/lost.json" '
        .passed_over | length==1 and .[0].from==$at[0].through and
        .[0].from<$lost[0].through and .[0].to>$lost[0].through' "$report/gap.json"
    guild_tool keys >"$report/keys"
    grep -Fxq 'work, messages and names: sealed with the current key' "$report/keys"
    absent_member
    guild_tool show --kind workspaces --key "$ws" --by exercise >"$report/owner.json"
    jq -e --arg ws "$ws" '.workspace.id==$ws and .workspace.owner=={type:"organization",id:"north"}' "$report/owner.json"
    guild_tool show --kind agents --key "$ws/$author" --by exercise >"$report/author.json"
    jq -e --slurpfile before "$report/employee.json" --arg ws "$ws" --arg rt "$runtime" '
        .workspace_id==$ws and .agent.id==$before[0].id and .agent.runtime_id==$rt and
        .agent.external_id=="author" and .agent.owner.type=="workspace" and
        .agent.takes_work==false and .agent.revision==$before[0].revision' "$report/author.json"
    guild_tool show --kind connections --key "$ws/$runtime" --by exercise >"$report/link.json"
    jq -e --arg ws "$ws" --arg rt "$runtime" '.connected and .connection.workspace_id==$ws and
        .connection.runtime_id==$rt and (.connection.scopes|sort)==["agents_manage","work_perform"]' "$report/link.json"
    guild_tool show --kind work_items --key "$ws/$ticket" --by exercise >"$report/recovered.json"
    jq -e --slurpfile original "$report/order.json" '
        .item as $r | $original[0] | .id==$r.id and .workspace_id==$r.workspace_id and
        .title==$r.title and .status==$r.status and .revision==$r.revision' "$report/recovered.json"
    guild_tool show --kind work_items --key "$ws/$(jq -er .id "$report/private.json")" \
        --by exercise >"$report/redacted.json"
    jq -e '.item.title=="Erased"' "$report/redacted.json"
    guild_tool erasures export >"$report/repeated"
    jq -se --slurpfile req "$report/request.json" '
        length==2 and .[1].erasures==1 and .[0].id==$req[0].id and .[0].state=="done"' "$report/repeated"
}
