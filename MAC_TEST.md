# Mac Direct-Play Smoke Test

## One Mac, Two Windows

Run:

```bash
./scripts/mac-smoke.sh loopback
```

The script builds 4con, creates isolated temporary identities, and opens windows titled `4con - Host` and `4con - Join`.

1. Wait for `ACCEPT PEER` to appear in the Host window.
2. Click `ACCEPT PEER`.
3. Play Red in the Join window and Yellow in the Host window.
4. Confirm each move appears in both windows and status alternates between acknowledgement and peer-turn messages.
5. Close the Join window to stop both instances.

## Two Macs

Both Macs must be on the same LAN. Disable VPN routing for the first test.

On the host Mac:

```bash
./scripts/mac-smoke.sh host
```

Allow incoming network connections if macOS prompts. Copy the complete `4con1:...` ticket printed in the terminal.

On the joining Mac, from its 4con checkout:

```bash
./scripts/mac-smoke.sh join '4con1:...'
```

Then accept the invitation in the Host window and play alternating turns. The joiner is Red because it initiates the existing identity-bound game invitation; the host is Yellow.

If the joiner cannot connect, verify TCP reachability from the joining Mac:

```bash
nc -vz HOST_LAN_IP 4242
```

Check that both Macs are on the same subnet and that the host firewall allows the `fourcon` binary.
