#!/bin/sh
# Keep the saturation counterexample reproducible. Pacing applies only to
# new rounds, never to failed requests or to the latency measurement.
sample_interval() {
    case $1 in
        unpaced) interval=0 ;;
        paced) interval=2 ;;
        *) return 2 ;;
    esac
}

pace_round() {
    if [ "$1" -gt 1 ] && [ "$interval" -gt 0 ]; then sleep "$interval"; fi
}

# Same nearest rank as lab/load/src/report.rs. Input is ordered integer
# microseconds, successful and failed requests together. Never time a miss as 0.
quantiles() {
    n=$#
    [ "$n" -gt 0 ] || return 2
    i=0 previous=0
    for us do
        case $us in ''|*[!0-9]*) return 2 ;; esac
        [ "$us" -ge "$previous" ] || return 2
        i=$((i+1))
        previous=$us
        if [ "$i" = $(((50*n+99)/100)) ]; then p50=$(((us+999)/1000)); fi
        if [ "$i" = $(((95*n+99)/100)) ]; then p95=$(((us+999)/1000)); fi
        if [ "$i" = $(((99*n+99)/100)) ]; then p99=$(((us+999)/1000)); fi
    done
    printf '%s %s %s %s\n' "$n" "$p50" "$p95" "$p99"
}

# An exact count is insufficient. A duplicate could offset a missing entry.
# Compare the authoritative sequence to the fixed operation plan, not the replies.
budget_sequence() {
    index=0
    while read -r revision key amount held; do
        index=$((index+1))
        [ "$revision" = "$((index+1))" ] && [ "$key" = "sample-$index" ] &&
            [ "$amount" = "$1" ] && [ "$held" = "$((index*$1))" ] || return 1
    done
    [ "$index" = "$2" ]
}

# Return 1 on a wrong result and 2 on a missing request or unknown transport.
sample_verdict() {
    [ "$3" = 0 ] || return 1
    [ "$1" -gt 0 ] && [ "$1" = "$2" ] && [ "$4" = 0 ] || return 2
}

# curl reports elapsed seconds through the last response byte. Keep non-2xx
# and transport failures in the file even when the client must stop.
timed_request() (
    : "${client:?}" "${site:?}" "${tenant:?}" "${slot:?}" "${samples:?}"
    route=$1 url=$2
    shift 2
    transport=0
    timing=$(curl -q --noproxy '*' --globoff -sS --max-time 8 \
        -H "@$client/browser.header" -H "Origin: $site" -H 'Content-Type: application/json' \
        -o "$client/reply" -w '%{http_code} %{time_total}' "$url" "$@") || transport=$?
    printf '%s %s %s %s %s\n' "$tenant" "$slot" "$route" "$transport" "$timing" >>"$samples"
    [ "$transport" = 0 ] || return 2
    case "$timing" in '200 '*) ;; *) return 1 ;; esac
)

# Emitted rows are tenant, slot, operation, curl exit, HTTP status and seconds.
# Use the entire timed set. Report unknown results separately from HTTP errors.
summarize_samples() (
    cd "$1" || exit 2
    printf 'class sent p50_ms p95_ms p99_ms http_errors transport_errors\n' >summary
    for kind in read write; do
        awk -v kind="$kind" '
            (kind=="write" ? $3=="write" : $3=="detail" || $3=="book") {
                if ($4!=0) unknown++; else if ($5!=200) bad++
                if (NF==6 && $6 ~ /^[0-9]+[.][0-9]+$/) printf "%.0f\n", 1000000*$6
                else exit 2
            }
            END {print bad+0, unknown+0 > (kind ".errors")}
        ' account.samples second.samples >"$kind.unsorted" || exit 2
        sort -n "$kind.unsorted" >"$kind.us" || exit 2
        rm "$kind.unsorted"
        # Integers only, emitted by the formatter above.
        # shellcheck disable=SC2046
        stats=$(quantiles $(cat "$kind.us")) || exit 2
        printf '%s %s %s\n' "$kind" "$stats" "$(cat "$kind.errors")" >>summary
    done
    cat summary
)

check_counts() (
    cd "$1" || exit 2
    for kind in read write; do
        case $kind in read) planned=200 ;; write) planned=100 ;; esac
        read -r bad unknown <"$kind.errors"
        sample_verdict "$planned" "$(wc -l <"$kind.us" | tr -d ' ')" "$bad" "$unknown" || exit $?
    done
)
