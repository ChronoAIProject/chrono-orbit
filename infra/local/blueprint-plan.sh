#!/bin/sh
# One explicitly approved synthetic request per invocation. No ambient Orbit credential.
set -eu
umask 077
root=$PWD
contract="$root/api/src/blueprint"
state="$root/.chrono-harness/state/blueprint/requests"
mkdir -p "$state"
model=${ORBIT_CODEX_MODEL:-gpt-6.2-sol}
header=${ORBIT_HEADER_FILE:-}
unset ORBIT_HEADER_FILE
fail() { echo "$1" >&2; exit 2; }
effort=${ORBIT_CODEX_EFFORT-high}
case "$effort" in low|medium|high) ;; *) fail 'Invalid local reasoning effort' ;; esac
project() {
    jq -e 'select(.job.request.synthetic==true and (.job.request.input|type=="object" and length>0 and all(.[]; type=="string")))|{request:.job.request,baseline,objects}' "$1"
}
bind_input() {
    if [ -s "$work/input.json" ]; then
        jq -e --slurpfile original "$work/input.json" '.==$original[0]' >/dev/null || fail "Request input changed"
    else
        (set -C; cat > "$work/input.json")
    fi
}
generate() {
    # Persist intent first. An interrupted response is not permission to send again.
    if [ ! -s "$work/answer" ]; then
        mkdir "$work/attempt" || { echo "Outcome unknown. Inspect the original Codex events. No second dispatch." >&2; exit 3; }
        cat "$contract/prompt.txt" "$work/input.json" > "$work/prompt"
        printf '%s\n' "$model" > "$work/model"
        printf '%s\n' "$effort" > "$work/effort"
        codex exec --ephemeral --no-read-memories --no-subagents --sandbox read-only \
            --web-search disabled --disable apps --disable shell_tool --disable unified_exec \
            --disable image_generation --disable view_image --disable multi_agent_v2 \
            -c 'mcp_servers={}' -c 'project_doc_max_bytes=0' --model "$model" --effort "$effort" \
            --cd "$work/attempt" --output-schema "$contract/outline.schema.json" --json \
            -o "$work/answer" - < "$work/prompt" > "$work/events.jsonl" 2> "$work/codex.stderr"
    fi
    jq -es 'length==1 and (.[0]|type=="object" and (.definition.objects|type=="array" and length>0)
        and (.sampleJson|fromjson|type=="object" and (.object|type=="string") and (.values|type=="object"))
        and (.assumptions|type=="array" and all(.[]; type=="string")))' "$work/answer" >/dev/null
    jq '.' "$work/answer" > "$work/outline.json"
    jq -s --arg model "$(cat "$work/model")" '{model:$model,turns:([.[]|select(.type=="turn.completed")]|length),usage:[.[]|select(.type=="turn.completed")|.usage],tools:[.[]|select(.type=="item.completed" and .item.type!="agent_message" and .item.type!="reasoning" and .item.type!="error")|.item.type],diagnostics:([.[]|select(.item.type=="error")]|length)}' "$work/events.jsonl" > "$work/counts.json"
    jq -e '.turns==1 and .tools==[] and .usage[0].input_tokens>0 and .usage[0].output_tokens>0' "$work/counts.json" >/dev/null
}
if [ "$#" = 2 ] && [ "$1" = --synthetic ]; then
    # Offline acceptance with a synthetic PlanWork export. Never import an Orbit session.
    work="$state/$(shasum -a 256 < "$2" | cut -d ' ' -f1)"
    mkdir -p "$work"
    input=$(project "$2")
    printf '%s\n' "$input" | bind_input
    generate
    printf '%s\n' "$work"
    exit
fi
[ "$#" = 3 ] && [ "$1" = --job ] || fail "Use --job ORGANIZATION REQUEST_ID or --synthetic FILE"
org=$2
id=$3
origin=${ORBIT_ORIGIN:-}
# The operator selects the local endpoint and header file. No redirects or proxy.
jq -en --arg origin "$origin" --arg org "$org" --arg id "$id" '
    ($origin|test("^http://(localhost|127[.]0[.]0[.]1):[1-9][0-9]{0,4}\\z")) and
    ($org|test("^[a-f0-9]{8}(-[a-f0-9]{4}){3}-[a-f0-9]{12}\\z")) and
    ($id|test("^[1-9][0-9]{0,14}\\z"))' >/dev/null || fail "Expected a local ORBIT_ORIGIN, UUID and request number"
[ -f "$header" ] && [ -r "$header" ] || fail "Set ORBIT_HEADER_FILE to your personal Orbit header file"
api="$origin/api/v1/companies/$org/blueprint"
orbit() {
    curl -q --noproxy '*' --fail --silent --show-error --max-time 30 \
        -H "@$header" -H "Origin: $origin" -H 'Accept: application/json' "$@"
}
job=$(orbit "$api/plans/$id")
author=$(printf '%s' "$job" | jq -er --argjson id "$id" '
    select(.job.id==$id and .job.request.synthetic==true)|.job.author|select(test("^[a-fA-F0-9-]{36}\\z"))')
personal() {
    # A pre-bound header file was already checked on the first GET.
    if grep -iq '^x-orbit-subject:' "$header"; then
        grep -Eiq "^x-orbit-subject:[[:space:]]*${author}[[:space:]]*$" "$header" || fail "Account changed"
        orbit "$@"
    else
        orbit -H "X-Orbit-Subject: $author" "$@"
    fi
}
scope=$(printf '%s\n' "$api" "$author" "$id" | shasum -a 256 | cut -d ' ' -f1)
work="$state/$scope"
mkdir -p "$work"
verify_version() {
    version=$(printf '%s' "$job" | jq -er '.job.result|numbers')
    personal "$api" | jq -e --argjson v "$version" --argjson id "$id" --arg a "$author" '
        .versions[]|select(.revision==$v and .author==$a and .draft==null and .plan.requestId==$id and .plan.generator==$a)
        |{revision,source,model:.plan.model,usage:.plan.usage,outline:.plan.outline}' > "$work/version.json"
    if [ -f "$work/outline.json" ]; then
        jq -e --slurpfile outline "$work/outline.json" --arg model "$(cat "$work/model")" \
            '.outline==$outline[0] and .model==$model' "$work/version.json" >/dev/null
    fi
    jq 'del(.outline)' "$work/version.json"
}
if printf '%s' "$job" | jq -e '.job.result!=null' >/dev/null; then
    verify_version
    exit
fi
# Persist a random per-executor claim. A different machine may never take over.
if [ ! -s "$work/claim" ]; then
    printf '%s' "$job" | jq -e '.job.claim==null' >/dev/null || fail "Already claimed elsewhere"
    (set -C; uuidgen | tr -d '-' | tr 'A-F' 'a-f' | cut -c 1-24 > "$work/claim")
fi
claim=$(cat "$work/claim")
post_change() {
    kind=$1
    # Keep the original revision and body across an ambiguous transport failure.
    if [ ! -f "$work/$kind.json" ]; then
        printf '%s' "$job" | jq -e --argjson change "$2" \
            '{expectedRevision:.revision,change:$change}' > "$work/$kind.json"
    fi
    personal -H 'Content-Type: application/json' -H "Idempotency-Key: $kind-$claim" \
        --data-binary "@$work/$kind.json" "$api" > "$work/$kind.receipt"
    job=$(personal "$api/plans/$id")
}
if printf '%s' "$job" | jq -e '.job.claim==null' >/dev/null; then
    post_change claim "$(jq -n --arg claim "$claim" --argjson id "$id" '{kind:"claimPlan",$claim,$id}')"
fi
printf '%s' "$job" | jq -e --arg claim "$claim" '.job.claim==$claim and .job.result==null' >/dev/null \
    || fail "This request belongs to another executor or has finished"
input=$(printf '%s' "$job" | project -)
printf '%s\n' "$input" | bind_input
if [ -n "${ORBIT_PLAN_RESUME:-}" ]; then
    # Reconcile an existing offline dispatch only when its projected input is identical.
    jq -en --arg ref "$ORBIT_PLAN_RESUME" '$ref|test("^[0-9a-f]{64}\\z")' >/dev/null || fail "Expected a request digest"
    old="$state/$ORBIT_PLAN_RESUME"
    [ -s "$old/answer" ] && [ -s "$old/events.jsonl" ] || fail "Missing original result"
    jq -e --slurpfile old "$old/input.json" '.==$old[0]' "$work/input.json" >/dev/null || fail "Source differs"
    if [ ! -s "$work/answer" ]; then
        mkdir "$work/attempt" || fail "Dispatch already started"
        cp "$old/model" "$old/events.jsonl" "$work"
        if [ -s "$old/effort" ]; then cp "$old/effort" "$work"; fi
        cp "$old/answer" "$work/answer"
    fi
fi
generate
job=$(personal "$api/plans/$id")
post_change complete "$(jq -en --arg claim "$claim" --argjson id "$id" \
    --slurpfile counts "$work/counts.json" --slurpfile outline "$work/outline.json" '
    $counts[0] as $c|{kind:"completePlan",$claim,$id,model:$c.model,outline:$outline[0],
    usage:{turns:$c.turns,tools:($c.tools|length),inputTokens:$c.usage[0].input_tokens,outputTokens:$c.usage[0].output_tokens}}')"
verify_version
