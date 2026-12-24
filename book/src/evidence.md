# Find a missing signal

## Convert CPU time into a comparable value

For a window of positive duration, divide the process CPU time by elapsed
wall time. A process using two cores for half a second each consumes one
core-equivalent over a one-second interval. Values above one are possible.

```text
query {}
cpu {}
^@window <sample> {
    cpu_ms ?busy; wall_ms ?elapsed;
    (+ ?process, + cpu, - ?job);
}
?cores = (?busy / ?elapsed);
^check (?cores > 0.8);
```

`cpu_ms ?busy` and `wall_ms ?elapsed` bind numeric attributes.
The computed binding `?cores` is evaluated per match. The check keeps
values strictly above 0.8. Both windows pass.

| Process | CPU ms | Wall ms | Average cores |
| --- | ---: | ---: | ---: |
| encoder | 920 | 1000 | 0.92 |
| indexer | 1350 | 1000 | 1.35 |

## Connect the evidence

```text
query {}
cpu {}
^@parent <spawn> { (+ ?launcher, - ?process); }
^@window <sample> {
    cpu_ms ?busy; wall_ms ?elapsed;
    (+ ?process, + cpu, - ?job);
}
!^@signal <progress> { (+ window); }
?cores = (?busy / ?elapsed);
^check (?cores > 0.8);
```

1. Bind a launcher and the process it started.
2. Use that same process in the first position of a CPU sample.
3. Reject the candidate if a progress edge points to that sample.
4. Calculate the average core use and apply the threshold.

The negative condition `!^@signal` refers to **window**, the pattern label
of the positive sample edge. A fresh variable there would ask a different
question. The indexer's event belongs to `catalog` and leaves `video`
untouched.

```text
?busy = 920, ?cores = 0.92, ?elapsed = 1000, ?job = export_job, ?launcher = runner, ?process = encoder
```

In the [lab](lab.md), replace 920 with 800. The ratio is exactly 0.8, so
the strict check drops the row. At 801 the row returns. Then remove the
negative condition to see the busy indexer return as well.

A missing signal is only meaningful relative to the observations available.
A collector that lost events can produce this same row. The next step is
to [mark the job for review](rules.md).
