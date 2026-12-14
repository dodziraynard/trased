#!/bin/sh
# Refreshes the community list of disposable email domains (CC0) that sign-up checks against.
# Source: https://github.com/disposable-email-domains/disposable-email-domains
# Our own additions live in assets/disposable-domains-own.txt and are not touched.
set -eu
cd "$(dirname "$0")/.."
curl -fsSL https://raw.githubusercontent.com/disposable-email-domains/disposable-email-domains/main/disposable_email_blocklist.conf -o assets/disposable-domains.txt.new
# A truncated download must not empty the list.
[ "$(wc -l < assets/disposable-domains.txt.new)" -gt 5000 ]
mv assets/disposable-domains.txt.new assets/disposable-domains.txt
wc -l assets/disposable-domains.txt
