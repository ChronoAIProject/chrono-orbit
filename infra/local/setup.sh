#!/bin/sh
# Provision the empty project-local NyxID via its public developer APIs.
set +x
set -eu
umask 077
nyx=http://localhost:${NYX_PORT:-13921}
site=http://localhost:${SITE_PORT:-5173}
transfer() { curl -q --noproxy '*' "$@"; }
mode=${1:-compose}
case $mode in
    compose) ;;
    lab)
        . infra/local/lab/identity/https.sh
        lab_identity_scope
        transfer() { lab_curl "$@"; }
        ;;
    *) exit 2 ;;
esac
cd "${APP_DEV_STATE:?missing cluster state}"
base=$nyx/api/v1
work=$(mktemp -d ./setup.XXXXXX)
trap 'rm -rf "$work"' EXIT
trap 'exit 130' HUP INT TERM

post() {
    path=$1
    shift
    transfer -fsS --max-time 15 -H 'Content-Type: application/json' "$@" "$base/$path"
}

account() {
    if [ -s "keys/$1.json" ]; then
        status=$(transfer -sS --max-time 15 -H 'Content-Type: application/json' \
            --data-binary "@keys/$1.json" -o "$work/login" -w '%{http_code}' "$base/auth/login")
        case $status in
            200) return ;;
            401) ;;
            *) echo "Local NyxID login returned HTTP $status" >&2; exit 1 ;;
        esac
    elif [ "$mode" = compose ]; then
        # Public development fixtures for the loopback-only Compose stack.
        # The lab, hosted deployments and pre-existing account files never use this branch.
        case $1 in
            account) printf '%s\n' '{"email":"admin@admin.test","password":"admin123456"}' ;;
            second)  printf '%s\n' '{"email":"user@user.test","password":"user123456"}' ;;
            *) exit 2 ;;
        esac >"keys/$1.json"
    else
        openssl rand -hex 24 >"$work/password"
        jq -Rn --arg email "$1@example.test" '{email:$email,password:input}' <"$work/password" >"keys/$1.json"
    fi
    if [ "$1" = account ]; then
        if [ "$mode" = compose ]; then
            sed -n 's/^NYXID_ADMIN_SETUP_SECRET=/Authorization: Bearer /p' nyxid.env >"$work/operator"
        else
            sed 's/^/Authorization: Bearer /' operator >"$work/operator"
        fi
        [ -s "$work/operator" ] || { echo 'Missing local NyxID setup credential' >&2; exit 2; }
        post auth/setup -H "@$work/operator" --data-binary @keys/account.json -o /dev/null
    else
        post admin/invite-codes -H "@$work/header" --data '{"max_uses":1}' -o "$work/invite"
        jq --slurpfile invite "$work/invite" '.invite_code = $invite[0].code' keys/second.json >"$work/register"
        post auth/register --data-binary "@$work/register" -o /dev/null
    fi
    post auth/login --data-binary "@keys/$1.json" -o "$work/login"
}

account account
jq -er '.access_token | select(length>0) | "Authorization: Bearer " + .' "$work/login" >"$work/header"
account second
jq -n --arg callback "$site/api/auth/nyxid/callback" '{
  "name":"Chrono App local", "client_type":"confidential", "allowed_scopes":["openid","profile"],
  "redirect_uris":[$callback],
  "delegation_scopes":"", "broker_capability_enabled":false
}' >"$work/config"
post developer/oauth-clients -H "@$work/header" -o "$work/client" --data-binary "@$work/config"
openssl rand -base64 32 >"$work/session"
jq -er --rawfile session "$work/session" '
    select(.id and .client_secret) |
    "NYXID_OAUTH_CLIENT_ID=\(.id)\nNYXID_OAUTH_CLIENT_SECRET=\(.client_secret)\nNYXID_OAUTH_ENCRYPTION_KEY=\($session)"
' "$work/client" >"$work/api.env"
mv "$work/api.env" api.env
