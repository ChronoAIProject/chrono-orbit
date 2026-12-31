#!/bin/sh
# Only for the paired local NyxID and its synthetic accounts.
local_consent() {
    # Discovery can point browsers at the NyxID frontend. Only send the
    # synthetic login to its paired API, with the original OAuth query.
    jq -Rser --arg prefix "$nyx/oauth/authorize?" --arg web "$consent_origin/oauth/authorize?" '
        select(startswith($prefix) or startswith($web)) |
        "url = " + (($prefix + (split("?")[1])) | @json)' "$work/redirect" > "$work/url"
    request -H "@$work/header" -K "$work/url" -o "$work/body" \
        -w '%{redirect_url}' > "$work/consent"
    if jq -Rse --arg prefix "$1?" 'startswith($prefix)' "$work/consent" >/dev/null; then
        mv "$work/consent" "$work/body"
    elif [ -s "$work/consent" ]; then
        jq -Rserj --arg prefix "$consent_origin/oauth-consent?" 'select(startswith($prefix)) |
            split("?")[1] + "&decision=allow"' "$work/consent" > "$work/form"
        request -H "@$work/header" --data-binary "@$work/form" \
            -o "$work/body" -w '%{redirect_url}' "$nyx/oauth/authorize/decision" >"$work/location"
        if [ -s "$work/location" ]; then
            jq -Rse --arg prefix "$1?" 'startswith($prefix)' "$work/location" >/dev/null
            mv "$work/location" "$work/body"
        fi
    fi

    # NyxID sends a Location for HTTPS and an HTML success page for loopback.
    jq -Rser --arg callback "$1?" --arg target "$2?" '
        split($callback)[1] | split("\"")[0] | gsub("&amp;"; "&") |
        select(test("(^|&)code=")) | "url = " + (($target + .) | @json)
    ' "$work/body" > "$work/url"
}
