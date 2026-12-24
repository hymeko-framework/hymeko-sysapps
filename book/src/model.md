# Read a signed hypergraph

Suppose a CPU monitor keeps only a process identifier and a percentage. It
can rank processes by cost. To ask who started a task, what job consumed the
time and whether anyone saw progress, we need relationships as well.

## A complete snapshot

```text
workstation {}
editor {}
runner {}
encoder {}
indexer {}
cpu {}
export_job {}
search_job {}

@start <spawn> { (+ editor, - runner); }
@export <spawn> { (+ runner, - encoder); }
@search <spawn> { (+ runner, - indexer); }

@video <sample> {
    cpu_ms 920; wall_ms 1000;
    (+ encoder, + cpu, - export_job);
}
@catalog <sample> {
    cpu_ms 1350; wall_ms 1000;
    (+ indexer, + cpu, - search_job);
}
@indexed <progress> { (+ catalog); }
```

[Open the source file](examples/host.hymeko)

The first declaration names the program. Each remaining plain declaration
names an entity in this snapshot. Each declaration beginning with `@` is an
edge. A tag such as `<spawn>` describes the relation.

| Edge | Ordered incidences | Interpretation in this model |
| --- | --- | --- |
| `start` | `+ editor, - runner` | The editor launched the runner. |
| `video` | `+ encoder, + cpu, - export_job` | The encoder used CPU time for the export job. |
| `indexed` | `+ catalog` | Progress was observed for that sample. |

We chose these signs and roles for this model. The first two inputs to
`video` are both positive. Their **positions** distinguish the process from
the resource. Swapping the two changes which pattern can match.

## Why make a sample an edge?

The process, resource and job belong to one observation. Keeping them
together gives the measurement its own name. That lets `indexed` refer
directly to `catalog`, an edge in its own right. An event attached only to a
process could accidentally clear an alert for a different job or interval.

In the [lab](lab.md), change `+ encoder, + cpu` to `+ cpu, + encoder` in
the video sample. Run **Busy without progress**. You should see zero matches
because the pattern requires the CPU in position two. Restore the host before
[following the launch edges](paths.md).
