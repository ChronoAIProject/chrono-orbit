#!/bin/sh
# Offline command boundary. The personal executor must never contact Orbit or Codex here.
set -eu
umask 077
project=$PWD
mkdir -p .chrono-harness/state/blueprint
sandbox=$(mktemp -d "$project/.chrono-harness/state/blueprint/executor.XXXXXXXX")
trap 'rm -rf "$sandbox"' EXIT
cd "$sandbox"
mkdir bin api api/src
ln -s "$project/api/src/blueprint" api/src/blueprint
export PATH="$sandbox/bin:$PATH"
export ORBIT_ORIGIN=http://localhost:23104 ORBIT_HEADER_FILE="$sandbox/fake.header"
export fixture="$project/api/tests/blueprint_plans.json"
export actor=80000000-0000-4000-8000-000000000001
org=80000000-0000-4000-8000-000000000002
: > fake.header
cat > bin/codex <<'MOCK'
#!/bin/sh
set -eu
[ -z "${ORBIT_HEADER_FILE:-}" ]
case "$*" in
    "exec --ephemeral --no-read-memories --no-subagents --sandbox read-only --web-search disabled --disable apps --disable shell_tool --disable unified_exec "*"--output-schema "*"outline.schema.json --json "* ) ;;
    *) exit 42 ;;
esac
while [ "$1" != "-o" ]; do shift; done
cat > prompt
if grep -q "$actor\|fake.header\|job.author" prompt; then exit 43; fi
grep -q 'consult\|咨询报告' prompt
echo run >> dispatches
if [ -f interrupt ]; then exit 44; fi
jq '.[0].outline' "$fixture" > "$2"
printf '%s\n' '{"type":"turn.completed","usage":{"input_tokens":100,"output_tokens":30}}'
MOCK
cat > bin/curl <<'MOCK'
#!/bin/sh
set -eu
case "$*" in *"@$PWD/fake.header"*) ;; *) exit 45 ;; esac
if [ -s fake.header ]; then
    case "$*" in *"X-Orbit-Subject:"*) exit 49 ;; esac
fi
body=
for arg do
    url=$arg
    case "$arg" in @*.json) body=${arg#@} ;; esac
done
case "$url" in
    */plans/1) cat job ;;
    */blueprint)
        if [ -z "$body" ]; then cat snapshot; exit; fi
        case "$*" in *"Idempotency-Key:"*) ;; *) exit 46 ;; esac
        jq -e --slurpfile job job '.expectedRevision==$job[0].revision and .change.id==1' "$body" >/dev/null
        kind=$(jq -r .change.kind "$body")
        echo "$kind" >> writes
        case "$kind" in
            claimPlan)
                jq --slurpfile body "$body" '.revision=2|.job.claim=$body[0].change.claim' job > next
                ;;
            completePlan)
                jq -e --slurpfile job job '.change|.claim==$job[0].job.claim and .usage.turns==1 and .usage.tools==0' "$body" >/dev/null
                jq '.revision=3|.job.result=3' job > next
                jq --arg actor "$actor" '{versions:[{revision:3,source:"codex",draft:null,author:$actor,
                   plan:(.change+{requestId:1,generator:$actor})}]}' "$body" > snapshot
                ;;
            *) exit 47 ;;
        esac
        mv next job
        if [ -f lose ] && [ "$kind" = completePlan ]; then exit 28; fi
        jq '{revision}' job ;;
    *) exit 48 ;;
esac
MOCK
chmod +x bin/codex bin/curl
request() {
    jq --arg author "$actor" '.[0].input|.revision=1|.job+= {id:1,$author,claim:null,result:null}' "$fixture" > job
}
execute_plan() {
    sh "$project/infra/local/blueprint-plan.sh" --job "$org" 1
}
request
if (ORBIT_ORIGIN=http://localhost:23104@external.invalid execute_plan) 2> rejected; then exit 1; fi
[ ! -e writes ]
jq '.job.request.synthetic=false' job > next
mv next job
if execute_plan; then exit 1; fi
[ ! -e writes ]
request
: > lose
status=0
execute_plan || status=$?
[ "$status" -eq 28 ]
printf 'X-Orbit-Subject: %s\n' "$actor" > fake.header
execute_plan > readback
jq -e '.revision==3 and .usage.outputTokens==30' readback >/dev/null
[ "$(cat dispatches)" = run ]
[ "$(cat writes)" = "$(printf 'claimPlan\ncompletePlan')" ]
: > interrupt
jq '.[1].input' "$fixture" > synthetic
status=0
sh "$project/infra/local/blueprint-plan.sh" --synthetic synthetic || status=$?
[ "$status" -eq 44 ]
status=0
sh "$project/infra/local/blueprint-plan.sh" --synthetic synthetic 2> rejected || status=$?
[ "$status" -eq 3 ]
[ "$(cat dispatches)" = "$(printf 'run\nrun')" ]
echo 'blueprint executor passed: local endpoint, synthetic projection, claim, no publication, lost reply, interrupted turn'
