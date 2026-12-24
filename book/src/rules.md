# Write a review edge

A query returns evidence to its caller. A rule can express a follow-up
action in the graph. Here the action is to add an inspection request.
The program never controls an operating-system process.

## Run one stage

In the [lab](lab.md), select **Create a review edge**, reset the host and
run the rule.

```text
rule {}
cpu {}
^@window <sample> {
    cpu_ms ?busy; wall_ms ?elapsed;
    (+ ?process, + cpu, - ?job);
}
!^@signal <progress> { (+ window); }
?cores = (?busy / ?elapsed);
^check (?cores > 0.8);
@case_file <inspect> { (+ ?process, - ?job); }
```

The marked declarations select the busy sample without progress. This rule
can also handle a process whose launcher is unknown. The unmarked
`@case_file` edge uses the process and job bound by the match.

The result includes this additional relation.

```text
@review_0_case_file <inspect> {
    (+encoder, -export_job);
}
```

The browser keeps this output separate until you choose **Use output as host**.
That button switches to the inspection query below. Run it to check the
meaning of the new relation independently of the generated edge name.

```text
query {}
^@flag <inspect> { (+ ?process, - ?job); }
```

```text
?job = export_job, ?process = encoder
```

## What happens on a second pass?

The rule checks for progress, so a review edge alone does not disqualify an
existing match. For repeated evaluation a system needs a policy for duplicate
requests. Try adding this condition immediately before the computed binding.

```text
!^@existing <inspect> { (+ ?process, - ?job); }
```

This excludes pairs that already had an inspection request when the pass
began. A live monitor might instead use the sample identity to keep
separate windows distinct.
