# Why does Nasi wake up overnight?

**27 December 2026 · Synology DSM 7.1.1-42962 Update 10 · CET**

The disks do hibernate. DSM recorded eight wake-ups between the afternoon
of 26 December and the morning of 27 December. The midnight disk routine
likely explains the first. We still need the trigger for the other seven.

## Tonight, 27 December

1. Keep the **20-minute** timeout. Ordinary hibernation logging is on.
2. Check **Support Center → Support Services → System Log Tools**.
   We haven't confirmed whether **Enable system hibernation debugging
   mode** is on. Enable it for this test and select **Wake up frequently**
   if offered. Record the start time.
3. Finish backups, leave any NAS directories in Terminal (`cd ~` on the Mac),
   eject NAS shares and close DSM tabs on both Macs. Exit NAS SSH sessions.
4. Leave the NAS connected to the network. Avoid checking it overnight.
   Note any intentional access so we can match it to the log.

## Next morning, 28 December

Note the time **before** opening DSM or SSH. That connection may wake
the disks. Run the following read-only commands **on the NAS over SSH**.

### 1. Find the wake-ups

```sh
cd /var/log
sudo grep -i 'hibernate from' scemd.log | tail -20
sudo grep -i 'wake up from deepsleep' kern.log | tail -30
sudo tail -20 synocrond-execute.log
```

Count one `hibernate from` line per event. Its leading timestamp is the
reported wake time. The bracketed time is when sleep began. Use the
**first** kernel wake line for the start of spin-up. Several disks may
wake in sequence. The same kernel lines can appear in three log files.

### 2. Look for the process just before spin-up

```sh
sudo ls -lh /var/log/hibernation*
sudo grep -i -B 20 'wake up from deepsleep' /var/log/hibernationFull.log
```

If only `hibernation.log` exists, use that filename in the second command.
Look for process names, PIDs and disk reads or writes **before** the first
wake line. A process that appears after spin-up may be reacting to it.
Keep the relevant excerpt locally and redact private paths before sharing.

If neither file exists, check the debugging setting. DSM's
**Support Center → Support Services → Generate Logs** can export a
`debug.dat` archive. Keep the archive private. See
[Synology's instructions](https://kb.synology.com/en-us/DSM/tutorial/How_do_I_generate_and_upload_DSM_SRM_system_logs_for_support_tickets).

**Turn off debugging after collecting the sample.** Debug log rotation
can itself cause wake-ups. Leave ordinary hibernation logging enabled.
See this [DSM 7 investigation](https://arathunku.com/b/2024/minimizing-iops-on-synology/).

### 3. Cross-check a suspicious minute

This example covers 05:13 and 05:14 on 27 December. Replace the date,
hour and minute pattern for a new event. For example, `06:4[23]` covers
06:42 and 06:43. Run on the NAS.

```sh
window='2026-12-27T05:1[34]:'
sudo grep -lE "$window" /var/log/*.log
sudo grep -E "$window" /var/log/messages /var/log/scemd.log
```

## What happened on 26–27 December

All times are local. Only the first sleep began on 26 December.
Durations use the reporting times in `scemd.log`.

| Sleep began | Wake reported | Time asleep |
|---|---|---|
| 16:23:06 | 00:01:14 | 7h 38m 08s |
| 00:50:43 | 00:52:43 | 2m 00s |
| 01:13:37 | 05:14:53 | 4h 01m 16s |
| 05:35:38 | 05:57:50 | 22m 12s |
| 06:18:40 | 06:43:03 | 24m 23s |
| 07:04:10 | 07:04:33 | 23s |
| 07:25:39 | 08:26:52 | 1h 01m 13s |
| 08:47:42 | 09:38:36 | 50m 54s |

**Midnight.** `disk_daily_routine.sh` ran at 00:01:14, exactly when DSM
reported the first wake-up. Built-in jobs continued until 00:29:14 even
with no user schedules. The disks slept again at 00:50:43. After the
next six wake-ups they returned to sleep in about 21 minutes each.

**05:14.** The kernel recorded `ata2` waking at 05:14:33 and `ata1` at
05:14:40. A temporary reset failure on `ata1` cleared by 05:14:53.
DSM applied disk settings afterwards. The ordinary logs showed the
sequence but didn't identify the initiating process.

**Mac mini.** On 26 December we saw Firefox traffic to DSM on port 5001
and recent SMB connections on port 445. Later checks found no NAS mounts,
shells under `/Volumes`, active backups or NAS connections during a
one-minute sample. The mynas preview only checks settings and dry runs.
These daytime checks leave overnight activity on both Macs unresolved.
AFP and Bonjour were disabled on the NAS. Indexing was reported off.

## If the cause is still unclear

When nobody needs the NAS and no transfers are running, try a separate
test with Ethernet disconnected and power left on. Allow at least 30
minutes for sleep. A longer observation is more useful because some
quiet periods lasted hours. Note when you reconnect. Compare the logs
with the connected night before changing services.

See [Synology's list of hibernation blockers](https://kb.synology.com/en-uk/DSM/tutorial/What_stops_my_Synology_NAS_from_entering_System_Hibernation).
