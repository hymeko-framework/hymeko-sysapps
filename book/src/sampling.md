# Connect a real sampler

The examples use a fixed, synthetic snapshot. A future native collector
could populate the same model from operating-system counters. This chapter
sets out a design and its failure cases.

## Keep the observations reproducible

1. Identify a process by its process ID and creation time. Separate lifetimes
   that reuse the same numeric ID.
2. Read cumulative user and kernel CPU times at both ends of a window.
   Measure elapsed time with a monotonic clock.
3. Emit a sample only if the process identity is stable, the counters
   are readable and monotonic, and elapsed time is positive.
4. Attach each progress event to its exact window. Record gaps in collection
   and exclude incomplete windows from any automatic escalation.

On Windows, [GetProcessTimes](https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-getprocesstimes)
provides the creation time and cumulative CPU times for an accessible process.
Keep the cost of reading these counters separate from the cost of matching
and drawing results.

## Choose a denominator

For the encoder, 920 ms per 1000 ms corresponds to 0.92 average cores.
On a machine with 24 logical processors this is about 3.83% of the total
logical CPU time. A threshold of 80% of the entire machine would miss it.

## Test the diagnosis

| Perturbation | Expected interpretation |
| --- | --- |
| Add one progress event to the encoder window | The candidate disappears. |
| Remove only the indexer event | Both processes are candidates. |
| Lose telemetry for the entire interval | The result is unknown. |
| Observe a single expensive frame | Collect more evidence before escalation. |

The first two cases can be explored in the [lab](lab.md). The last two
require collection health and history beyond this snapshot. A production
diagnostic should show the evidence and allow the operator to decide.
