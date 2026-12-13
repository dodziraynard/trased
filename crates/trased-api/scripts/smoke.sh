#!/bin/sh
# End-to-end check of browser sessions, run inside the trased-api container:
#
#   trased-smoke
#
# It creates a throwaway API key, drives one session against real sites, and
# revokes the key on the way out. The key is never printed. Exits non-zero on
# the first failure.

U="http://localhost:${TRASED_PORT:-2030}"
SECRET="zq-secret-7731"

K=$(trased-api keys create smoke-test | grep '^key:' | cut -d' ' -f2)
KID=$(trased-api keys list | grep ' smoke-test$' | grep ' active ' | tail -1 | cut -d' ' -f1)
[ -n "$K" ] && [ -n "$KID" ] || { echo "FAIL could not create a key"; exit 1; }
S=""
cleanup() {
    [ -n "$S" ] && c -o /dev/null -X DELETE "$U/v1/sessions/$S"
    trased-api keys revoke "$KID" >/dev/null
    rm -f /tmp/smoke.json
}
trap cleanup EXIT

c() { curl -s -m 60 -H "Authorization: Bearer $K" -H "Content-Type: application/json" "$@"; }
code() { c -o /dev/null -w '%{http_code}' "$@"; }
pass() { echo "PASS $1"; }
fail() { echo "FAIL $1"; exit 1; }

R=$(c -d '{"url":"https://example.com"}' "$U/v1/sessions")
S=$(echo "$R" | sed -n 's/.*"id":"\([^"]*\)".*/\1/p')
echo "$R" | grep -q 'Example Domain' && [ -n "$S" ] && pass "open a real site" || fail "open a real site: $R"

L=$(c "$U/v1/sessions/$S/look")
I=$(echo "$L" | grep -o '\[[0-9]*\] link' | head -1 | tr -dc 0-9)
[ -n "$I" ] && pass "look lists a link" || fail "look: $L"

R=$(c -d "{\"action\":\"click\",\"id\":$I}" "$U/v1/sessions/$S/act")
echo "$R" | grep -q 'iana.org' && pass "click follows the link" || fail "click: $R"

[ "$(c "$U/v1/sessions/$S/screenshot" | wc -c)" -gt 5000 ] && pass "screenshot" || fail "screenshot"

R=$(c -d '{"url":"https://github.com/login"}' "$U/v1/sessions/$S/navigate")
echo "$R" | grep -q '"status":200' && pass "navigate to a sign-in page" || fail "navigate: $R"

L=$(c "$U/v1/sessions/$S/look")
P=$(echo "$L" | grep -o '\[[0-9]*\] textbox ..Password' | head -1 | cut -d']' -f1 | tr -dc 0-9)
[ -n "$P" ] && pass "password field found" || fail "password field: $L"

R=$(c -d "{\"action\":\"type\",\"id\":$P,\"text\":\"$SECRET\"}" "$U/v1/sessions/$S/act")
echo "$R" | grep -q '"ok":true' && pass "type into it" || fail "type: $R"

c "$U/v1/sessions/$S/look" | grep -q "$SECRET" && fail "look leaks the password" || pass "look hides the password"

c -X POST "$U/v1/sessions/$S/snapshots" > /tmp/smoke.json
[ "$(wc -c < /tmp/smoke.json)" -gt 10000 ] && pass "snapshot" || fail "snapshot"
grep -q "$SECRET" /tmp/smoke.json && fail "snapshot leaks the password" || pass "snapshot has no password"

[ "$(code -d '{"url":"http://127.0.0.1:2030/health"}' "$U/v1/sessions/$S/navigate")" = 400 ] && pass "loopback refused" || fail "loopback refused"
# The database's hostname only resolves inside the private network.
DBHOST=$(echo "$DATABASE_URL" | sed -n 's/.*@\([^:/]*\).*/\1/p')
if [ -n "$DBHOST" ]; then
    [ "$(code -d "{\"url\":\"http://$DBHOST/\"}" "$U/v1/sessions/$S/navigate")" = 400 ] && pass "internal host refused" || fail "internal host refused"
fi

R=$(c "$U/v1/sessions/$S/markdown?max_chars=4000")
echo "$R" | grep -q '"markdown":"' && echo "$R" | grep -qi 'sign in' && pass "whole-page markdown" || fail "markdown: $R"

[ "$(c "$U/v1/sessions/$S/screenshot?full_page=true" | wc -c)" -gt 5000 ] && pass "full-page screenshot" || fail "full-page screenshot"

[ "$(code -X DELETE "$U/v1/sessions/$S")" = 204 ] && pass "close" || fail "close"
[ "$(code "$U/v1/sessions/$S/look")" = 404 ] && pass "closed session is gone" || fail "closed session is gone"
S=""

# One-shot capture: open, capture, destroy, in one call.
R=$(c -d '{"url":"https://example.com","markdown":true,"max_chars":2000}' "$U/v1/capture")
echo "$R" | grep -q 'Example Domain' && echo "$R" | grep -q '"status":200' && pass "capture as markdown" || fail "capture markdown: $R"

c -d '{"url":"https://example.com","screenshot":true,"full_page":true,"viewport":{"width":390,"height":844},"delay_ms":500}' "$U/v1/capture" > /tmp/smoke.json
# A plain page makes a small PNG, so check for the PNG itself (its first bytes, in base64), not a size.
grep -q '"format":"png"' /tmp/smoke.json && grep -q '"data":"iVBORw0KGgo' /tmp/smoke.json && pass "capture as a screenshot" || fail "capture screenshot"

[ "$(code -d '{"url":"https://example.com"}' "$U/v1/capture")" = 400 ] && pass "capture with nothing asked is refused" || fail "capture with nothing asked"

# Every configured browser can hold a session at once, and one more is turned away.
SLOTS=$(echo "$TRASED_BROWSER_SLOTS" | tr ',' '\n' | grep -c .)
OPEN=""
for i in $(seq 1 "$SLOTS"); do
    ID=$(c -d '{"url":"https://example.com"}' "$U/v1/sessions" | sed -n 's/.*"id":"\([^"]*\)".*/\1/p')
    [ -n "$ID" ] && OPEN="$OPEN $ID"
done
FULL=$(code -d '{"url":"https://example.com"}' "$U/v1/sessions")
for ID in $OPEN; do c -o /dev/null -X DELETE "$U/v1/sessions/$ID"; done
COUNT=$(echo $OPEN | wc -w)
[ "$COUNT" = "$SLOTS" ] && [ "$FULL" = 503 ] && pass "$SLOTS sessions at once, the next is turned away" || fail "concurrency: opened $COUNT of $SLOTS, next answered $FULL"

echo "ALL PASS"
