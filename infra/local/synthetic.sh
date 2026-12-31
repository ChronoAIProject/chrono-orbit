#!/bin/sh
# Deterministic, local stream-json consumer. No repository, model or tool calls.
set -eu
IFS= read -r message
case $message in
    *ORBIT_LOCAL_19_PLUS_23*) answer=$((19 + 23)) ;;
    *) echo 'Expected the Orbit local arithmetic work item' >&2; exit 2 ;;
esac
printf '%s\n' '{"type":"user","isReplay":true}'
printf '{"type":"result","subtype":"success","result":"ORBIT_LOCAL_SUM=%s"}\n' "$answer"
