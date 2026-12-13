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
