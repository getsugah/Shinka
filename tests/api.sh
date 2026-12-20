#!/bin/bash
set -euo pipefail
: "${SHINKA_TEST_MODEL:?}"
cli=${SHINKA_BIN:-target/release/shinka}
dir=$(mktemp -d)
export XDG_DATA_HOME=$dir
pid=
stop_server(){
 if [[ -n "$pid" ]];then
    kill -TERM "$pid" 2>/dev/null || true
    wait "$pid"
    pid=
 fi
}
trap stop_server EXIT
"$cli" models import "$SHINKA_TEST_MODEL" >"$dir/model"
"$cli" models list |jq -e 'length==1'
"$cli" optimize --model "$SHINKA_TEST_MODEL" --device cpu --context 512 >"$dir/report"
"$cli" profiles activate 1
"$cli" run --prompt Once --tokens 10 |jq -e '.generation.text|length>0'
if "$cli" serve --bind 0.0.0.0 --port 0 >"$dir/out" 2>&1;then exit 1;fi
if timeout 3 "$cli" serve --bind 0.0.0.0 --port 18789 >"$dir/out" 2>&1;then exit 1;fi
grep -q 'obligatoires' "$dir/out"
openssl req -x509 -newkey rsa:2048 -nodes -days 1 -subj '/CN=localhost' -addext 'subjectAltName=IP:127.0.0.1' -keyout "$dir/key" -out "$dir/cert" 2>/dev/null
umask 077
openssl rand -hex 32 >"$dir/token"
printf 'Authorization: Bearer %s\n' "$(cat "$dir/token")" >"$dir/auth"
for scheme in http https;do
 args=()
 opts=()
 base=$scheme://127.0.0.1:18789
 if [[ $scheme == https ]];then
    args=(--tls-cert "$dir/cert" --tls-key "$dir/key" --token-file "$dir/token")
    opts=(--cacert "$dir/cert" -H "@$dir/auth")
 fi
 "$cli" serve --port 18789 "${args[@]}" >"$dir/$scheme.log" 2>&1 & pid=$!
 for i in {1..100};do
    kill -0 "$pid" || { tail "$dir/$scheme.log";exit 1; }
    if curl -fs "${opts[@]}" "$base/health" >/dev/null;then break;fi
    sleep .1
 done
 if [[ $scheme == https ]];then
    test "$(curl -s --cacert "$dir/cert" -w '%{http_code}' -o /dev/null "$base/v1/models")" = 401
 fi
 curl -fsS "${opts[@]}" "$base/api/status"|jq -e '.ready and .profile==1'
 for endpoint in /api/models /api/profiles /api/optimizations /api/hardware /v1/models; do
    curl -fsS "${opts[@]}" "$base$endpoint"|jq -e 'length>0'
 done
 test "$(curl -s "${opts[@]}" -w '%{http_code}' -o /dev/null -H 'Origin: https://example.com' "$base/api/status")" = 403
 test "$(curl -s "${opts[@]}" -w '%{http_code}' -o /dev/null "$base/tools")" = 404
 curl -fsS "${opts[@]}" "$base/v1/chat/completions" -H 'Content-Type: application/json' -d '{"model":"shinka","messages":[{"role":"user","content":"Once"}],"max_tokens":12}' |jq -e '.choices[0].message.content|length>0'
 curl -fsS "${opts[@]}" "$base/v1/completions" -H 'Content-Type: application/json' -d '{"prompt":"Once","max_tokens":10,"stream":true}' >"$dir/stream"
 grep -Fq '[DONE]' "$dir/stream"
 stop_server
 echo "$scheme OK"
done
