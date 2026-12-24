# The missing progress event

An editor starts a runner. The runner launches a video encoder and a search indexer.
Both keep the CPU busy. **Which job would you inspect first?**

<div class="sample-strip" aria-label="Two measurements over one second">
  <div><small>ENCODER</small><strong>0.92 cores</strong><span>Progress unknown</span></div>
  <div><small>INDEXER</small><strong>1.35 cores</strong><span>Progress recorded</span></div>
</div>

The indexer used more CPU time, but it reported progress. The encoder used
920 ms of CPU time in one second and has no progress record for that interval.
Start with the encoder. A missing event alone cannot establish that it is stuck.

## Try it in the browser

The lab runs the public HyMeKo compiler and matcher locally in WebAssembly.
Both editors contain synthetic data. Changing the host changes the evidence.
Changing the pattern changes the question.

<div id="pattern-lab">
  <div class="lab-controls">
    <label for="preset">Example</label>
    <select id="preset">
      <option value="investigate">Busy without progress</option>
      <option value="spawn">Direct children</option>
      <option value="chain">Two launches</option>
      <option value="reachable">All descendants</option>
      <option value="load">CPU time per window</option>
      <option value="mark">Create a review edge</option>
      <option value="inspect">Read review edges</option>
    </select>
    <button type="button" id="reset-lab">Reset</button>
  </div>
  <label for="graph">Host graph</label>
  <textarea id="graph" rows="9" spellcheck="false" aria-label="Host graph"></textarea>
  <label id="pattern-label" for="pattern">Pattern</label>
  <textarea id="pattern" rows="10" spellcheck="false"></textarea>
  <div class="lab-controls">
    <button type="button" id="run-lab" disabled>Run query</button>
    <button type="button" id="apply-result" hidden>Use output as host</button>
    <span id="lab-status" role="status">Loading examples…</span>
  </div>
  <pre id="result" tabindex="0" aria-label="Output"></pre>
</div>

**First experiment.** Append this edge to the host and run the query again.

```text
@frame <progress> { (+ video); }
```

The result changes from one row to zero. The observation still reports 920 ms.
Only the evidence for that particular window changed. Try moving the edge to
`catalog` instead. Can either of two events for the indexer explain the encoder?

The example selector keeps edits to the host. **Reset** restores the starting
graph and the selected example. The two numbers above describe the original
snapshot. For the native version see [Run the examples locally](running.md).
