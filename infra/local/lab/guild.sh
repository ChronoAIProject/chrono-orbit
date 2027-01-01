#!/bin/sh
# Loaded only after the lab entry point verifies context, owner and namespace.
guild_version() {
    : "${lab:?lab root required}"
    found=$(kubectl get job/guild-version -o name --ignore-not-found) || return
    if [ -z "$found" ]; then
        kubectl create -f "$lab/guild-version.yaml" || return
    fi
    kubectl wait job/guild-version --for=condition=complete --timeout=110s || return
    version=$(kubectl logs job/guild-version) || return
    [ "$version" = 'guild 1.0.0 e9af3b3cdb0a13f0f712f9ae825063ab39544f9d' ] ||
        { fail 'unexpected Guild executable'; return 2; }
    printf '%s\n' "$version"
}

guild_database() {
    kubectl exec guild-mongo-0 -- env BOOTSTRAP="$1" mongosh --quiet --norc admin --eval '
        const secret = key => require("fs").readFileSync("/run/private/"+key,"utf8").trim()
        if (!db.auth("bootstrap", secret("root")).ok) quit(1)
        if (!db.hello().setName) {
          if (process.env.BOOTSTRAP !== "yes") quit(2)
          const result = rs.initiate({_id:"guild",members:[{_id:0,host:"guild-mongo:27017"}]})
          if (!result.ok) quit(1)
        }
        const admin = connect("mongodb://guild-mongo:27017/admin?replicaSet=guild&serverSelectionTimeoutMS=30000")
        if (!admin.auth("bootstrap", secret("root")).ok) quit(1)
        const target = admin.getSiblingDB("guild")
        if (!target.getUser("guild")) {
          if (process.env.BOOTSTRAP !== "yes") quit(2)
          target.createUser({user:"guild",pwd:secret("password"),roles:["readWrite"]})
        }
        if (admin.hello().setName !== "guild" || !admin.hello().isWritablePrimary) quit(1)
        print(admin.version(), admin.hello().me)'
}

guild_material() {
    existing=$(kubectl get secret/guild-mongo secret/guild-valkey configmap/guild-trust \
        sts/guild-mongo pvc/db-guild-mongo-0 secret/guild-service --ignore-not-found -o name)
    initialize=no
    if [ -z "$existing" ] && [ ! -e "$guild" ]; then
        initialize=yes
        guild_storage
        kubectl create secret generic guild-mongo --from-file="$guild/mongo"
        kubectl create secret generic guild-valkey --from-file="$guild/valkey"
        kubectl create configmap guild-trust --from-file="$guild/valkey/ca.crt"
    else
        kubectl get pvc/db-guild-mongo-0 -o name
        same_material secret/guild-mongo secret generic guild-mongo --from-file="$guild/mongo"
        same_material secret/guild-valkey secret generic guild-valkey --from-file="$guild/valkey"
        same_material configmap/guild-trust configmap guild-trust --from-file="$guild/valkey/ca.crt"
    fi
    openssl verify -verify_hostname guild-valkey -CAfile "$guild/valkey/ca.crt" "$guild/valkey/server.crt"
    kubectl apply -f "$lab/guild-storage.yaml"
    kubectl rollout status sts/guild-mongo --timeout=180s
    kubectl rollout status deploy/guild-valkey --timeout=120s
    guild_database "$initialize"
}

guild_deploy() {
    service_url=$board_url
    openssl verify -CAfile "$LAB_STATE/ca.crt" -verify_hostname guild.test "$APP_DEV_STATE/tls.crt"
    guild_version
    kubectl apply -f "$lab/guild-quota.yaml"
    kubectl apply -f "$lab/isolation.yaml"
    guild_material
    guild_configure "$site"
    present=$(kubectl get secret/guild-service -o name --ignore-not-found)
    if [ -z "$present" ]; then
        kubectl create secret generic guild-service --from-env-file="$guild/service.env"
    else
        same_material secret/guild-service secret generic guild-service --from-env-file="$guild/service.env"
    fi
    issuer=$(kubectl -n kube-system get service chrono-app-lab-issuer -o jsonpath='{.spec.clusterIP}')
    sed "s/ISSUER_IP/$issuer/g" "$lab/guild.yaml" >"$work/guild.yaml"
    kubectl apply -f "$work/guild.yaml"
    kubectl rollout status deploy/guild --timeout=240s
}

guild_replicas() {
    kubectl get pods -l app.kubernetes.io/name=guild -o json >"$evidence/pods.json"
    jq -er '
        [.items[] | select(.metadata.deletionTimestamp==null)] | select(length>=2) |
        select(all(.[]; any(.status.conditions[]; .type=="Ready" and .status=="True") and
            .spec.securityContext.runAsUser==65532 and
            any(.status.containerStatuses[]; .name=="guild" and .ready and
                (.imageID|endswith("sha256:6c114519f9f2b6681e289ac6cf85fb93e7e38d82fed56a04528b4158e972ddb9"))))) |
        .[].metadata.name' "$evidence/pods.json" >"$evidence/replicas"
    shards=0
    while read -r pod; do
        kubectl exec "$pod" -c guild -- /guild --version >"$evidence/$pod-version"
        grep -Fx 'guild 1.0.0 e9af3b3cdb0a13f0f712f9ae825063ab39544f9d' "$evidence/$pod-version"
        kubectl exec "$pod" -c readiness -- curl -q --noproxy '*' -fsS --max-time 5 \
            http://127.0.0.1:8080/readyz >"$evidence/$pod-ready"
        jq -e '.status=="ready" and .version=="1.0.0"' "$evidence/$pod-ready"
        kubectl exec "$pod" -c readiness -- curl -q --noproxy '*' -fsS --max-time 5 \
            http://127.0.0.1:9090/metrics >"$evidence/$pod-metrics"
        grep -Ex 'guild_valkey_up 1(\.0+)?' "$evidence/$pod-metrics"
        held=$(awk '$1=="guild_shards_held"{print $2}' "$evidence/$pod-metrics")
        case $held in ''|*[!0-9]*) return 1 ;; esac
        shards=$((shards+held))
    done <"$evidence/replicas"
    [ "$shards" -eq 64 ] || { echo "Expected 64 shares, found $shards" >&2; return 1; }
    kubectl wait hpa/guild --for=condition=ScalingActive --timeout=125s
    kubectl get hpa guild -o json >"$evidence/hpa.json"
    jq -e '.spec.minReplicas>=2 and .spec.maxReplicas<=3 and
        any(.status.conditions[]; .type=="ScalingActive" and .status=="True")' "$evidence/hpa.json"
    kubectl get networkpolicy,resourcequota -o json >"$evidence/isolation.json"
    jq -e 'any(.items[]; .kind=="ResourceQuota" and .metadata.name=="lab-resources" and
        .spec.hard==.status.hard and .status.used["requests.memory"]!=null)' "$evidence/isolation.json"
}

guild_refused() {
    if [ "$1" != 1 ] || ! grep -F 'Connection refused' "$2"; then
        echo 'No conclusive cross-service refusal' >&2
        return 1
    fi
}

guild_network() {
    # Test the same Service from one allowed client and one excluded client.
    # The separate allowed read also checks the excluded client's DNS and route.
    kubectl exec deploy/nyxid -c backend -- curl -q --noproxy '*' -fsS --max-time 5 \
        http://guild:8080/readyz >"$evidence/allowed"
    jq -e '.status=="ready"' "$evidence/allowed"
    code=$(kubectl exec deploy/nyxid -c backend -- curl -q --noproxy '*' -sS --max-time 5 \
        -w '%{http_code}' -o /dev/null http://guild:8080/v1/me)
    [ "$code" = 401 ] || return 1
    kubectl exec deploy/guild-valkey -- wget -q -T 5 -O /dev/null http://nyxid:13921/api/v1/public/config
    rc=0
    kubectl exec deploy/guild-valkey -- wget -T 5 -O /dev/null http://guild:8080/readyz \
        2>"$evidence/denied" || rc=$?
    guild_refused "$rc" "$evidence/denied"
}

guild_cross_read() {
    jq -Rser '[split("\n")[]|split("\t")|select(.[0]=="#HttpOnly_guild.test" and
        .[5]=="__Host-guild_session")| .[5]+"="+.[6]]|select(length==1)|"Cookie: "+.[0]' \
        "$guild/cookie" >"$work/header"
    while read -r pod; do
        ip=$(kubectl get pod "$pod" -o jsonpath='{.status.podIP}')
        kubectl exec -i deploy/nyxid -c backend -- curl -q --noproxy '*' -fsS --max-time 8 \
            -H @- -H "Origin: $board_url" -H 'Host: guild.test:28443' "http://$ip:8080/v1/$target" \
            <"$work/header" >"$work/$pod"
        jq -e --arg pod "$pod" --slurpfile expected "$1" \
            'select(.==$expected[0]) | {pod:$pod,key,status,result}' "$work/$pod" >"$evidence/$pod-result"
        cat "$evidence/$pod-result"
    done <"$evidence/replicas"
}

stop_tunnels() {
    for pid in $forwards; do kill -TERM "$pid" 2>/dev/null || :; done
    for pid in $forwards $drains; do wait "$pid" || :; done
    rm -r "$work"
}

forward_service() {
    if lsof -nP -iTCP:"$2" -sTCP:LISTEN >/dev/null; then
        echo "Local port $2 is in use" >&2
        return 2
    fi
    fifo=$work/$1
    mkfifo "$fifo"
    kubectl port-forward --address 127.0.0.1 "service/$1" "$2:$3" >"$fifo" &
    forwards="$forwards $!"
    exec 3<"$fifo"
    IFS= read -r started <&3 || return 1
    [ "$started" = "Forwarding from 127.0.0.1:$2 -> $3" ] || return 1
    cat <&3 >/dev/null &
    drains="$drains $!"
    exec 3<&-
}

lab_guild() {
    set +x
    . infra/local/guild.sh
    . infra/local/consent.sh
    . infra/local/guild-identity.sh
    . infra/local/guild-order.sh
    . infra/local/lab/identity/https.sh
    . infra/local/lab/identity/material.sh
    export APP_DEV_STATE="$LAB_STATE/identity"
    lab_identity_scope
    guild=$LAB_STATE/guild
    clients=$guild/clients
    board_url=https://guild.test:28443
    guild_http() { lab_curl --resolve guild.test:28443:127.0.0.1 "$@"; }
    request() {
        if [ "$nyx" = "$runner_login" ]; then
            curl -q --noproxy '*' --globoff -fsS --max-time 20 "$@"
        else
            guild_http -fsS --max-time 20 "$@"
        fi
    }
    runner_url=http://127.0.0.1:25444
    runner_login=http://127.0.0.1:25445
    work=$(mktemp -d "$LAB_STATE/guild-work.XXXXXX")
    forwards='' drains=''
    trap stop_tunnels EXIT
    trap 'exit 130' HUP INT TERM
    case $1 in
        guild-connect|guild-runner)
            guild_runner_version
            forward_service guild 25444 8080
            forward_service nyxid 25445 13921
            if [ "$1" = guild-connect ]; then
                guild_connect
            else
                "$gr" --settings "$guild/runner.toml"
            fi
            return ;;
        guild-order|guild-offline) guild_order "$1"; return ;;
    esac
    evidence=$(mktemp -d "$LAB_STATE/guild-readback.XXXXXX")
    printf 'Guild readback in %s\n' "$evidence"
    record_images "$evidence"
    if [ "$1" = guild ]; then guild_deploy; fi
    guild_replicas
    guild_network
    if [ "$1" = guild-recovery ]; then
        . infra/local/guild-recovery.sh
        guild_recovery
        guild_board
        guild_cross_read "$receipts/final.json"
    fi
    if [ "$1" = guild-result ]; then
        guild_order guild-result
        guild_cross_read "$guild/$order-final.json"
    fi
    lab_curl --resolve guild.test:28443:127.0.0.1 -fsS --max-time 12 "$board_url/readyz" >"$evidence/ingress"
    jq -e '.status=="ready" and .version=="1.0.0"' "$evidence/ingress"
}
