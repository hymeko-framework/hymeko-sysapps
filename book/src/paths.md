# Follow a process tree

The host has three launches. A direct relationship, a path of exactly two
edges and an arbitrary nonempty path answer three different questions.

```text
editor
└── runner
    ├── encoder
    └── indexer
```

## Direct children

```text
query {}
^@link <spawn> { (+ ?parent, - ?child); }
```

The caret asks the matcher to find an edge. `link` is a label local to the
pattern. The host can use any name for the matching edge. The variables
`?parent` and `?child` capture the endpoints.

```text
?child = encoder, ?parent = runner
?child = indexer, ?parent = runner
?child = runner, ?parent = editor
```

## Exactly two launches

```text
query {}
^@first <spawn> { (+ ?root, - ?middle); }
^@next <spawn> { (+ ?middle, - ?leaf); }
```

The shared variable `?middle` joins the two matches. It must bind the same
declaration in both edges. Of the three initial candidates, only the edge
from the editor to the runner has a child that launches more processes.

```text
?leaf = encoder, ?middle = runner, ?root = editor
?leaf = indexer, ?middle = runner, ?root = editor
```

## All descendants

```text
query {}
editor {}
^+@path <spawn> { (+ editor, - ?descendant); }
```

Here `editor` is an anchor. The `^+` mark follows one or more matching binary
edges. This asks for reachable endpoints and leaves intermediate nodes
unbound. The runner now appears alongside its two children.

```text
?descendant = encoder
?descendant = indexer
?descendant = runner
```

**Experiment.** Append `writer {}` and
`@output <spawn> { (+ encoder, - writer); }` to the [host in the lab](lab.md).
The reachability query finds the writer. With the two-edge query, look at
which process fills `?root` in the additional row. It is the runner.
