#!/bin/sh
set -eu
umask 077

. infra/local/lab/context.sh
lab=infra/local/lab
profile=chrono-app-lab
common=$(git rev-parse --path-format=absolute --git-common-dir)
export LAB_STATE="$common/chrono-app/reliability"
export KUBECONFIG="$LAB_STATE/kubeconfig"
export PATH="$LAB_STATE/bin:$PATH"
unset DOCKER_CONTEXT DOCKER_TLS_VERIFY DOCKER_CERT_PATH DOCKER_HOST
export DOCKER_HOST="unix://$HOME/.colima/$profile/docker.sock"
mkdir -p "$LAB_STATE/bin"

. infra/local/lab/clients.sh

start_cluster() {
    if [ ! -f "$LAB_STATE/owner" ]; then
        command -v lsof >/dev/null || fail 'lsof is required to check local ports'
        if lsof -nP -iTCP:26443 -iTCP:28443 -sTCP:LISTEN >/dev/null; then
            fail 'localhost ports 26443 and 28443 must be available'
        fi
        profiles=$(colima list --json)
        printf '%s\n' "$profiles" | jq -se 'all(.[]; .name != "chrono-app-lab")' >/dev/null ||
            fail 'profile belongs to another installation'
        free=$(df -k . | awk 'END {print $4}')
        [ "$free" -ge 73400320 ] || fail 'first boot requires 70 GiB free'
        printf '%s\n' "$common" >"$LAB_STATE/owner"
    fi
    [ "$(cat "$LAB_STATE/owner")" = "$common" ] || fail 'foreign lab'
    colima start "$profile" --activate=false --ssh-config=false --mount none \
        --runtime docker --cpus 16 --memory 48 --disk 60
    docker info --format '{{.Name}} {{.Architecture}} {{.NCPU}}'
    clusters=$(k3d cluster list -o json)
    if printf '%s\n' "$clusters" | jq -e 'length == 0' >/dev/null; then
        [ ! -f "$LAB_STATE/uid" ] || fail 'previous cluster missing, preserve evidence'
        k3d cluster create "$profile" --servers 1 --agents 3 \
            --image rancher/k3s:v1.35.0-k3s1 --api-port 127.0.0.1:26443 \
            --port '127.0.0.1:28443:443@loadbalancer' \
            --k3s-node-label 'lab-role=worker@agent:*' \
            --kubeconfig-update-default=false --kubeconfig-switch-context=false \
            --wait --timeout 240s
    else
        printf '%s\n' "$clusters" | jq -e 'length == 1 and .[0].name == "chrono-app-lab"' >/dev/null ||
            fail 'unexpected cluster'
    fi
    k3d kubeconfig get "$profile" >"$KUBECONFIG.new"
    mv "$KUBECONFIG.new" "$KUBECONFIG"
    check_context
    if [ ! -f "$LAB_STATE/uid" ]; then
        kubectl apply -f "$lab/isolation.yaml"
        kubectl get ns chrono-app-lab -o jsonpath='{.metadata.uid}' >"$LAB_STATE/uid"
    fi
    check_namespace
    kubectl config set-context --current --namespace=chrono-app-lab
    kubectl apply -f "$lab/isolation.yaml"
    wait_for_heartbeats || fail 'missing fresh heartbeats from all four nodes'
    kubectl wait node --all --for=condition=Ready --timeout=180s
    kubectl get nodes -o json | jq -e '
        (.items|length)==4 and ([.items[]|select(.metadata.labels["lab-role"]=="worker")]|length)==3'
    kubectl label node -l node-role.kubernetes.io/control-plane=true \
        svccontroller.k3s.cattle.io/enablelb=true --overwrite
    # Keep name resolution and the observer up when a worker fails.
    for service in coredns metrics-server; do
        kubectl wait -n kube-system "deploy/$service" --for=create --timeout=180s
        kubectl patch -n kube-system "deployment/$service" --type=merge \
            -p '{"spec":{"template":{"spec":{"nodeSelector":{"node-role.kubernetes.io/control-plane":"true"}}}}}'
        kubectl rollout status -n kube-system "deploy/$service" --timeout=180s
    done
    kubectl wait --for=condition=Available apiservice/v1beta1.metrics.k8s.io --timeout=120s
    kubectl wait -n kube-system deploy/traefik --for=create --timeout=180s
    kubectl rollout status -n kube-system deploy/traefik --timeout=180s
    kubectl wait -n kube-system daemonset -l svccontroller.k3s.cattle.io/svcname=traefik \
        --for='jsonpath={.status.desiredNumberScheduled}=1' --timeout=120s
    kubectl top nodes
}

. infra/local/lab/images.sh

case "${1-}" in
    up)
        clients
        start_cluster
        require_cluster
        build_images
        image_names
        sh "$lab/storage/up.sh"
        sh "$lab/seed.sh"
        sh "$lab/identity/up.sh"
        sh "$lab/identity/check.sh"
        sh "$lab/identity/check.sh" session
        ;;
    cluster) clients; start_cluster ;;
    build) require_cluster; build_images ;;
    storage) require_cluster; kubectl apply -f "$lab/isolation.yaml"; sh "$lab/storage/up.sh" ;;
    storage-check) require_cluster; sh "$lab/storage/check.sh" ;;
    identity) require_cluster; image_names; sh "$lab/identity/up.sh" ;;
    identity-check) require_cluster; image_names; sh "$lab/identity/check.sh" ;;
    guild|guild-check|guild-connect|guild-runner|guild-order|guild-result|guild-offline|guild-recovery)
        require_cluster
        . infra/local/lab/guild.sh
        lab_guild "$1" ;;
    session) require_cluster; image_names; sh "$lab/identity/check.sh" session ;;
    seed) require_cluster; sh "$lab/seed.sh" ;;
    contracts) require_cluster; sh "$lab/contracts.sh" ;;
    fault|scale|rollout|migration|websocket|node) require_cluster; sh "$lab/exercise.sh" "$1" ;;
    network|overload) require_cluster; sh "$lab/network/check.sh" "$1" ;;
    steady|step|spike|soak) require_cluster; sh "$lab/run.sh" "$1" ;;
    down)
        [ "$(cat "$LAB_STATE/owner")" = "$common" ] || fail 'foreign lab'
        colima stop "$profile" ;;
    *) fail 'expected lab-cluster or lab-down' ;;
esac
