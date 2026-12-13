#!/usr/bin/env bash
# Seed deterministic demo data for the vhs tapes.
# Expects TCT_DATA_DIR to point at a fresh directory.
set -euo pipefail

TCT=${TCT:-./target/debug/tct}

$TCT boards --create Demo
$TCT lists Demo --create "To Do"
$TCT lists Demo --create "Done"
$TCT cards Demo --create "To Do" "Fix login flow"
$TCT cards Demo --edit "Fix login flow" --description "Token expires too early."
$TCT cards Demo --create "To Do" "Redesign dashboard"
$TCT cards Demo --create "Done" "Ship release notes"
$TCT labels Demo --create bug
$TCT labels Demo --assign "Fix login flow" bug
$TCT checklist Demo "Fix login flow" --add "Reproduce"
$TCT checklist Demo "Fix login flow" --add "Write failing test"
$TCT checklist Demo "Fix login flow" --toggle 1
$TCT labels Demo --create urgent
for l in feature chore docs; do $TCT labels Demo --create "$l"; done

# card LIST TITLE [LABELS (comma-separated)] [DESCRIPTION] [DUE] [CHECKLIST (|-separated)] [DONE COUNT]
card() {
    local list=$1 title=$2 labels=${3:-} desc=${4:-} due=${5:-} items=${6:-} done=${7:-0} l i
    $TCT cards Demo --create "$list" "$title"
    [ -z "$desc" ] || $TCT cards Demo --edit "$title" --description "$desc"
    [ -z "$due" ] || $TCT cards Demo --edit "$title" --due "$due"
    if [ -n "$labels" ]; then
        IFS=, read -ra ls <<<"$labels"
        for l in "${ls[@]}"; do $TCT labels Demo --assign "$title" "$l"; done
    fi
    if [ -n "$items" ]; then
        IFS='|' read -ra its <<<"$items"
        for l in "${its[@]}"; do $TCT checklist Demo "$title" --add "$l"; done
        for ((i = 1; i <= done; i++)); do $TCT checklist Demo "$title" --toggle "$i"; done
    fi
}

# A realistic backlog (long enough that the list scrolls) with varied detail.
card "To Do" "Add dark mode to the settings page" feature "Follow the OS setting, with a manual override." 2027-03-31
card "To Do" "Migrate CI to GitHub Actions" chore "Port the pipeline; the release job runs last." "" \
    "Port the test job|Port the build job|Port the release job" 1
card "To Do" "Fix typo in the onboarding email" bug
card "To Do" "Rate-limit the public API" feature,urgent "100 requests per minute and key; return 429 with Retry-After." 2027-02-15
card "To Do" "Upgrade PostgreSQL to 17" chore "" "" "Test the migration on staging|Schedule the maintenance window"
# Long, with headings: demo.tape reads it in the focus view (z) and jumps between headings.
IFS= read -r -d '' runbook <<'EOF' || true
# On-call runbook

What to do when the pager goes off. Keep it short, keep it current.

## Before your shift

- Check that the pager app is logged in and **not muted**.
- Read the handover notes of the previous shift.
- Make sure you can reach the VPN, the dashboards and the database replicas.

## When an alert fires

1. Acknowledge it within 5 minutes.
2. Open the dashboard linked in the alert.
3. Decide: is the customer impact real?
4. If yes, open an incident; if not, tune the alert afterwards.

### Severity

| Level | Impact                       | Response        |
|-------|------------------------------|-----------------|
| SEV1  | Everyone is down             | Page the lead   |
| SEV2  | A feature is down            | Fix in hours    |
| SEV3  | Degraded, workaround exists  | Next work day   |

### Talking to customers

Post a status page update within 15 minutes of a SEV1 or SEV2, then every
30 minutes until it is resolved. Say what is broken, not why.

## Common fixes

### Disk full

Rotate the logs with `logrotate -f /etc/logrotate.conf`, then find what grew.

### Slow queries

Check the query plan, then look for a missing index:

```sql
EXPLAIN ANALYZE SELECT * FROM orders WHERE customer_id = 42;
```

### Expired certificates

Renew with `certbot renew` and reload the proxy.

## After the incident

> [!important]
> Write the postmortem within two working days. Blameless, with a timeline
> and at most three follow-up actions, each with an owner.

Hand over open issues to the next shift in the on-call channel.
EOF
card "To Do" "Write an on-call runbook" docs "$runbook" 2027-04-30
card "To Do" "Cache product images on the CDN" feature "Cache for a week; purge on upload."
card "To Do" "Add CSV export to reports"
card "To Do" "Investigate slow search queries" bug "p95 went from 80 ms to 400 ms after the last release." "" \
    "Reproduce on staging|Check the query plan|Add the missing index" 1
card "To Do" "Replace the deprecated auth library" chore,urgent "Security fixes have stopped upstream." 2027-01-20
card "To Do" "Localize error messages" feature
card "To Do" "Clean up unused feature flags" chore

# Done
$TCT labels Demo --assign "Ship release notes" docs
card "Done" "Set up error tracking" chore "" "" "Create the project|Add the SDK|Alert on new errors" 3
card "Done" "Fix broken password reset link" bug,urgent "The link pointed at the staging host."
card "Done" "Publish the v1.2 changelog" docs
$TCT boards --create Roadmap
$TCT lists Roadmap --create "Q1"
$TCT lists Roadmap --create "Q2"
$TCT cards Roadmap --create "Q1" "Security audit"
$TCT cards Roadmap --create "Q2" "Mobile app"

