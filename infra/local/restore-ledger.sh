#!/bin/sh
# Model the contracts still outside the isolated Guild service. These are
# exercise collections only, never Orbit or NyxID persistence formats.
retire_database() {
    owner=$(docker inspect --format '{{.Id}} orbit.restore={{index .Config.Labels "orbit.restore"}} {{.HostConfig.NetworkMode}}' "$1") || return
    [ "$owner" = "$1 $2 none" ] || return 2
    docker stop -t 5 "$1" >/dev/null || return
    docker rm -v "$1"
}

clock_gate() {
    [ "$1" -ge 0 ] && [ "$1" -le 300 ] && [ "$2" -ge 0 ] && [ "$2" -le 3600 ]
}

db_command() {
    docker exec "$node" mongosh --quiet --norc --json=relaxed \
        'mongodb://127.0.0.1/ledger?replicaSet=exercise' --eval "db.runCommand($2)" \
        >"$report/$1.json" || return
    jq -e '.ok==1 and .writeErrors==null and .writeConcernError==null' "$report/$1.json" >/dev/null
}

update_rows() {
    cmd=$(jq -cn --argjson update "$2" \
        '{update:"journal",updates:[$update],writeConcern:{w:"majority",j:true}}') || return
    db_command "$1" "$cmd" || return
    jq -e --argjson n "$3" '.nModified==$n' "$report/$1.json" >/dev/null
}

rows() {
    docker exec "$node" mongoexport --quiet --db ledger --collection "$1" \
        --sort '{"_id":1}' --jsonArray >"$report/$2.json"
}

cache() {
    # Each call gets a different, empty Redis. Only the rebuildable summary
    # enters the cache. Never restore an authorization from it.
    docker run --rm --pull never --network none --label "$restore_label" --cap-drop ALL \
        --memory 64m --cpus 0.5 --user 999:999 --entrypoint sh "$redis" -ec '
        redis-server --daemonize yes --save "" --dir /tmp --pidfile /tmp/redis.pid --logfile /tmp/redis.log
        redis-cli -e --raw DBSIZE
        redis-cli -e --raw MSET practice:north:issue "$1" practice:south:issue "$2"
        redis-cli -e --raw MGET practice:north:issue practice:south:issue
        redis-cli -e SHUTDOWN NOSAVE' sh "$2" "$3" >"$report/$1.cache"
    [ "$(cat "$report/$1.cache")" = "$(printf '0\nOK\n%s\n%s' "$2" "$3")" ]
}

build_summary() {
    db_command "$1-project" '{"aggregate":"journal","pipeline":[{"$project":{"org":1,"rev":1,"minor":1}},
        {"$out":"summary"}],"cursor":{}}'
    rows summary "$1"
    jq -e --slurpfile facts "$report/$2.json" '
        .==($facts[0]|map({_id,org,rev,minor})) and map(.org)==["north","south"]' "$report/$1.json"
    north=$(jq -er '.[0].minor' "$report/$1.json")
    south=$(jq -er '.[1].minor' "$report/$1.json")
    cache "$1" "$north" "$south"
}

seed_ledger() {
    db_command indexed '{"createIndexes":"journal","indexes":[{"name":"tenant_step","unique":true,
        "key":{"issuer":1,"org":1,"key":1}}]}'
    docs=$(jq -cn --arg ws "$ws" --arg ticket "$ticket" --arg author "$author" '
        {insert:"journal",writeConcern:{w:"majority",j:true},documents:[
            {_id:1,issuer:"practice",org:"north",key:"issue",rev:7,workspace:$ws,work:$ticket,
             asset:"draft",employee:$author,grantRef:"A",active:true,minor:0,proof:null},
            {_id:2,issuer:"practice",org:"south",key:"issue",rev:5,workspace:"other",work:"other",
             asset:"kept",employee:"other",grantRef:"B",active:true,minor:23,proof:"previous"}]}')
    db_command inserted "$docs"
    jq -e '.n==2' "$report/inserted.json"
    rows journal checkpoint
    build_summary before checkpoint
}

record_window() {
    # The provider and permission authority survive the failed database.
    # Capture their records outside the dump. There is no resend path.
    db_command external '{"insert":"outside","documents":[
        {"_id":1,"issuer":"practice","org":"north","key":"issue","ref":"new","amount":19},
        {"_id":2,"issuer":"practice","org":"south","key":"issue","ref":"previous","amount":23}],
        "writeConcern":{"w":"majority","j":true}}'
    db_command revoked '{"insert":"permissions","documents":[
        {"_id":"A","org":"north","active":false},{"_id":"B","org":"south","active":true}],
        "writeConcern":{"w":"majority","j":true}}'
    rows outside provider
    rows permissions authorization
    update_rows settled '{"q":{"_id":1,"rev":7},"u":{"$set":{"rev":8,"asset":"delivered",
        "active":false,"minor":19,"proof":"new"}}}' 1
    rows journal committed
}

# Full-record equality alone would let a stale backup attest to itself.
# Match by issuer, organization and key, including multiplicity and amounts.
compare_rows() {
    jq -n --slurpfile saved "$report/$1.json" --slurpfile auth "$report/authorization.json" \
        --slurpfile provider "$report/provider.json" --slurpfile expected "$report/committed.json" '
        def scope: [.issuer,.org,.key];
        $saved[0] as $j | $provider[0] as $p | $auth[0] as $a |
        {different: (($expected[0]-$j)+($j-$expected[0])|map(._id)|unique),
         effects: [ $j[] as $r | select(
            ([$p[]|select(scope==($r|scope))|[.ref,.amount]])!=[[$r.proof,$r.minor]]
            ) | $r._id ],
         grants: [ $j[] as $r | select(
            ([$a[]|select(.org==$r.org and ._id==$r.grantRef)|.active])!=[$r.active]
            ) | $r._id ],
         counts: [$j,$p,$a]|map(length)}' >"$report/$2.json" || return
    jq -e '.counts==[2,2,2] and .different==[] and .effects==[] and .grants==[]' "$report/$2.json" >/dev/null
}

reconcile_ledger() {
    rows journal restored
    jq -es '.[0]==.[1]' "$report/checkpoint.json" "$report/restored.json"
    db_command missing-view '{"listCollections":1,"filter":{"name":"summary"}}'
    jq -e '.cursor.firstBatch==[]' "$report/missing-view.json"
    db_command indexes '{"listIndexes":"journal"}'
    jq -e 'any(.cursor.firstBatch[]; .name=="tenant_step" and .unique and
        .key=={issuer:1,org:1,key:1} and (.key|keys_unsorted)==["issuer","org","key"])' "$report/indexes.json"
    rc=0
    compare_rows restored frozen || rc=$?
    [ "$rc" = 1 ]
    jq -e '.different==[1] and .effects==[1] and .grants==[1]' "$report/frozen.json"
    # Only the known version can be repaired. The same operation again
    # matches nothing, including the other tenant with the same key.
    repair=$(jq -ecn --slurpfile old "$report/checkpoint.json" --slurpfile end "$report/committed.json" \
        --slurpfile provider "$report/provider.json" --slurpfile auth "$report/authorization.json" \
        --slurpfile recovered "$report/recovered.json" --slurpfile employee "$report/author.json" '
        $old[0][0] as $o | $end[0][0] as $n |
        select($o.work==$recovered[0].item.id and $o.workspace==$recovered[0].item.workspace_id and
            $o.employee==$employee[0].agent.id and $o.workspace==$employee[0].workspace_id and
            $n==($o+{rev:($o.rev+1),asset:"delivered",active:false,minor:$n.minor,proof:$n.proof}) and
            [$auth[0][]|select(.org==$o.org and ._id==$o.grantRef)|.active]==[false] and
            [$provider[0][]|select(.issuer==$o.issuer and .org==$o.org and .key==$o.key)|[.ref,.amount]]
            ==[[$n.proof,$n.minor]] and $n.proof=="new" and $n.minor==19) | {q:$o,u:$n}')
    update_rows recovered-step "$repair" 1
    update_rows replay "$repair" 0
    rows journal reconciled
    compare_rows reconciled differences
    build_summary rebuilt committed
}

# The legacy reader uses minor. The next one tolerates an incomplete backfill.
read_both() {
    (
        rows journal "$1-old" || exit 1
        jq -e 'map([._id,.rev,.minor])' "$report/$1-old.json" >"$report/$1-legacy.json"
    ) &
    old_reader=$!
    (
        rows journal "$1-new" || exit 1
        jq -e 'select(all(.[]; .amount==null or .amount=={minor:.minor,revision:.rev})) |
            map([._id,.rev,(.amount.minor // .minor)])' "$report/$1-new.json" >"$report/$1-compatible.json"
    ) &
    new_reader=$!
    first=0 second=0
    wait "$old_reader" || first=$?
    wait "$new_reader" || second=$?
    [ "$first:$second" = 0:0 ]
    jq -se '.[0]==.[1] and .[0]==(.[2]|map([._id,.rev,.minor]))' \
        "$report/$1-legacy.json" "$report/$1-compatible.json" "$report/committed.json"
}

migrate_ledger() {
    batch='{"q":{"amount":{"$exists":false}},"multi":true,"u":[{"$set":{"amount":{"minor":"$minor","revision":"$rev"}}}]}'
    # Lose the migrator immediately after one committed batch. A new process
    # must find remaining rows from persisted state alone.
    first_batch=$(printf '%s\n' "$batch"|jq -c '.q._id=1')
    stopped=0
    (update_rows partial "$first_batch" 1 || exit 1; exit 75) || stopped=$?
    printf '%s\n' "$stopped" >"$report/interrupted.exit"
    [ "$stopped" = 75 ]
    read_both interrupted
    (update_rows resume "$batch" 1)
    update_rows again "$batch" 0
    read_both expanded
    rollback='{"q":{"amount":{"$exists":true},"forward":{"$exists":false}},"multi":true,"u":{"$unset":{"amount":""}}}'
    rollback_allowed "$report/expanded-new.json"
    update_rows rollback "$rollback" 2
    rows journal rolled-back
    compare_rows rolled-back rollback-differences
    update_rows expand "$batch" 2
    read_both compatible
    # First new-format write. The point of no return is global, not per row.
    update_rows new-write '{"q":{"_id":1,"rev":8,"amount.revision":8},"u":{"$set":{
        "forward":true,"rev":9,"amount.revision":9,"asset":"archived"}}}' 1
    rows journal irreversible
    refused=0
    rollback_allowed "$report/irreversible.json" || refused=$?
    printf '%s\n' "$refused" >"$report/rollback-denied.exit"
    [ "$refused" = 1 ]
    jq -e 'any(.[]; .forward==true and .rev==9)' "$report/irreversible.json"
    update_rows forward '{"q":{"_id":1,"forward":true,"rev":9},"u":{"$set":{
        "rev":10,"amount.revision":10,"asset":"delivered","corrects":9}}}' 1
    rows journal fixed
    jq -e --slurpfile facts "$report/committed.json" '
        .==($facts[0]|map(.amount={minor:.minor,revision:.rev})|
            .[0]+={rev:10,forward:true,corrects:9,amount:{minor:19,revision:10}})' "$report/fixed.json"
}

rollback_allowed() {
    jq -e 'length==2 and all(.[]; has("forward")|not)' "$1" >/dev/null
}
