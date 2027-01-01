#!/bin/sh
# Isolated, synthetic only. There is no user-selectable DB, dump, network or
# destination. The application and the cluster never need to be running.
set -eu
umask 077
. infra/local/restore-guild.sh
. infra/local/restore-ledger.sh

: "${DOCKER_CONTEXT:?select the dedicated local engine}" "${RESTORE_ENGINE:?pin its ID}"
: "${GUILD_MOCK_ARCHIVE:?provide the official Linux archive for the local engine}"
[ -z "${DOCKER_HOST:-}${APP_DEV_PORT_BASE:-}${APP_DEV_STATE:-}" ] || exit 2
case $(docker context inspect "$DOCKER_CONTEXT" --format '{{.Endpoints.docker.Host}}') in
    unix:///*) ;;
    *) echo 'Expected a local Docker socket' >&2; exit 2 ;;
esac
[ "$(docker info --format '{{.ID}}')" = "$RESTORE_ENGINE" ] || exit 2

# Resolve only pinned Compose inputs, without invoking its build or startup.
pinned() {
    image=$(sed -n "s|^    image: $1@sha256:|$2@sha256:|p" infra/local/compose.yaml)
    printf '%s\n' "$image" | grep -Eq '^[a-z0-9./-]+@sha256:[a-f0-9]{64}$' || return 2
    docker image inspect --format '{{.Id}}' "$image" >&2 || return
    printf '%s\n' "$image"
}
mongo=$(pinned '&guild-mongo mongo:8[.]0[.]26' mongo)
guild_image=$(pinned 'ghcr.io/chronoaiproject/chrono-guild:1[.]0[.]0' ghcr.io/chronoaiproject/chrono-guild)
http=$(pinned 'ghcr.io/chronoaiproject/nyxid/frontend:0[.]81[.]0' ghcr.io/chronoaiproject/nyxid/frontend)
redis=$(pinned 'redis:8[.]6[.]2-alpine' redis)
mock_package "$(docker image inspect "$mongo" --format '{{.Architecture}}')"

base="$PWD/.chrono-harness/state/restore"
mkdir -p "$base"
report=$(mktemp -d "$base/run.XXXXXXXX")
printf 'Offline practice %s\n' "$report"
scratch="$report/private"
mkdir "$scratch"
restore_label="orbit.restore=$(openssl rand -hex 16)"
readonly restore_label
printf '%s\n' "$restore_label" >"$report/owner"
node='' seed_pid=''
retire() {
    [ -n "$node" ] || return 0
    retire_database "$node" "$restore_label" >>"$report/retired" || return
    node=
}
finish() {
    rc=$?
    trap - EXIT
    retire || rc=1
    if [ -n "$seed_pid" ]; then
        if [ -n "$node" ]; then kill "$seed_pid" 2>/dev/null || :; fi
        wait "$seed_pid" || rc=1
    fi
    docker container ls -aq --filter "label=$restore_label" >"$report/remaining" || rc=1
    for record in "$report"/*-node.json; do
        [ -s "$record" ] || continue
        volumes=$(jq -er '.volumes[]' "$record") || rc=1
        for vol in $volumes; do
            docker volume ls -q --filter "name=^$vol$" >>"$report/remaining" || rc=1
        done
    done
    [ ! -s "$report/remaining" ] || rc=1
    rm -rf "$scratch" || rc=1
    printf '%s\n' "$rc" >"$report/exit"
    exit "$rc"
}
trap finish EXIT
trap 'exit 130' INT TERM HUP
git rev-parse HEAD >"$report/revision"
shasum -a 256 infra/local/restore*.sh infra/local/compose.yaml >"$report/inputs"
printf '%s\n' "$mongo" "$guild_image" "$http" "$redis" "$digest $package" >"$report/versions"
cp "$GUILD_MOCK_ARCHIVE" "$scratch/mock.tar.gz"
printf '%s  %s\n' "$digest" "$scratch/mock.tar.gz" | shasum -a 256 -c -
tar -xOzf "$scratch/mock.tar.gz" "$package/guild" >"$scratch/guild"
chmod 755 "$scratch/guild"
GUILD_MOCK_KEY=$(openssl rand -hex 32)
GUILD_MASTER_KEYS="1:$(printf %s "$GUILD_MOCK_KEY" | openssl dgst -sha256 -binary | openssl base64 -A)"
GUILD_MONGODB_URL='mongodb://127.0.0.1:27017/?replicaSet=exercise&serverSelectionTimeoutMS=15000'
export GUILD_MOCK_KEY GUILD_MASTER_KEYS GUILD_MONGODB_URL GUILD_MONGODB_DATABASE

new_node() {
    node=$(docker run --pull never --network none --label "$restore_label" \
        --memory 448m --memory-swap 448m --cpus 1 --cap-drop ALL --security-opt no-new-privileges \
        --user 999:999 --init -d --entrypoint sleep "$mongo" infinity)
    docker inspect "$node" >"$scratch/inspect"
    jq -e --arg node "$node" '
        .[0] | select(.Id==$node and .HostConfig.NetworkMode=="none" and
          (.HostConfig.PortBindings|length)==0 and (.Mounts|length)==2 and
          all(.Mounts[];.Type=="volume" and (.Name|test("^[a-f0-9]{64}$")))) |
        {id:.Id,image:.Image,net:.HostConfig.NetworkMode,volumes:[.Mounts[].Name]}' \
        "$scratch/inspect" >"$report/$1-node.json"
    docker exec "$node" mongod --fork --logpath /tmp/db.log --replSet exercise \
        --bind_ip 127.0.0.1 --wiredTigerCacheSizeGB 0.25 --oplogSize 64
    docker exec "$node" mongosh --quiet --norc --json=relaxed 'mongodb://127.0.0.1/admin?directConnection=true' \
        --eval 'db.runCommand({"replSetInitiate":{"_id":"exercise","members":[{"_id":0,"host":"127.0.0.1:27017"}]}})' \
        >"$report/$1-init.json"
    jq -e '.ok==1' "$report/$1-init.json"
    docker exec "$node" mongosh --quiet --norc --json=relaxed "$GUILD_MONGODB_URL" \
        --eval 'db.adminCommand({"hello":1})' >"$report/$1-hello.json"
    jq -e '.setName=="exercise" and .isWritablePrimary' "$report/$1-hello.json"
}

GUILD_MONGODB_DATABASE=guild_source
new_node source
docker exec "$node" mongodump --version >"$report/tools"
docker exec "$node" mongorestore --version >>"$report/tools"
guild_tool --version >>"$report/tools"
seed_guild
seed_ledger
point=$(date +%s)
printf '%s\n' "$point" >"$report/point"
for db in guild_source ledger; do
    set --
    if [ "$db" = ledger ]; then set -- --excludeCollection=summary; fi
    docker exec "$node" mongodump --quiet --numParallelCollections=1 --db "$db" \
        --archive --gzip "$@" >"$scratch/$db.gz"
done
(cd "$scratch"; shasum -a 256 guild_source.gz ledger.gz >"$report/dumps")
record_erasure
record_window
fault=$(date +%s)
printf '%s\n' "$fault" >"$report/fault"
retire

GUILD_MONGODB_DATABASE=guild_restored
new_node target
jq -es '.[0].id!=.[1].id and (.[0].volumes - .[1].volumes)==.[0].volumes' \
    "$report/source-node.json" "$report/target-node.json"
(cd "$scratch"; shasum -a 256 -c "$report/dumps")
for db in guild_source ledger; do
    set --
    if [ "$db" = guild_source ]; then set -- --nsFrom 'guild_source.*' --nsTo 'guild_restored.*'; fi
    docker exec -i "$node" mongorestore --stopOnError --numParallelCollections=1 \
        --archive --gzip "$@" <"$scratch/$db.gz" 2>"$report/$db.restore"
done
check_guild
reconcile_ledger
ready=$(date +%s)
jq -n --argjson point "$point" --argjson fault "$fault" --argjson ready "$ready" '
    {point:$point,fault:$fault,verified:$ready,pointLagSeconds:($fault-$point),
     offlineRecoverySeconds:($ready-$fault)}' >"$report/clock.json"
clock_gate "$((fault-point))" "$((ready-fault))"
migrate_ledger
cat "$report/clock.json"
