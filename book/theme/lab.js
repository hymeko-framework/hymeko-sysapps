(() => {
    const lab = document.getElementById("pattern-lab");
    if (!lab) return;

    const field = id => lab.querySelector("#" + id);
    const graph = field("graph");
    const pattern = field("pattern");
    const preset = field("preset");
    const run = field("run-lab");
    const apply = field("apply-result");
    const result = field("result");
    const status = field("lab-status");
    const samples = new Map();
    let worker, timer;

    function clearRun() {
        worker?.terminate();
        clearTimeout(timer);
        apply.hidden = true;
        result.textContent = "";
        result.removeAttribute("data-error");
        status.textContent = "Ready";
        run.disabled = false;
    }

    function fail(message) {
        clearRun();
        result.setAttribute("data-error", "");
        result.textContent = String(message);
        status.textContent = "Could not run";
    }

    function select() {
        clearRun();
        pattern.value = samples.get(preset.value);
        const rewrite = preset.value === "mark";
        field("pattern-label").textContent = rewrite ? "Rule" : "Pattern";
        run.textContent = rewrite ? "Run rule" : "Run query";
    }

    function evaluate() {
        clearRun();
        const rewrite = preset.value === "mark";
        run.disabled = true;
        status.textContent = "Running…";
        try {
            worker = new Worker(new URL("worker.js", document.baseURI), { type: "module" });
            worker.onmessage = ({ data }) => {
                if (data.error !== undefined) return fail(data.error);
                clearRun();
                result.textContent = data.output;
                apply.hidden = !rewrite;
                status.textContent = rewrite ? "Rewritten graph" : "Query complete";
            };
            worker.onerror = event => fail(event.message || "Build the WebAssembly package and serve the book over HTTP.");
            timer = setTimeout(() => fail("Time limit reached. Try a smaller pattern."), 12000);
            worker.postMessage({ host: graph.value, source: pattern.value, rewrite });
        } catch (error) {
            fail(error);
        }
    }

    async function start() {
        const keys = ["host", ...Array.from(preset.options, option => option.value)];
        await Promise.all(keys.map(async key => {
            const response = await fetch("examples/" + key + ".hymeko");
            if (!response.ok) throw new Error("Cannot load " + key);
            samples.set(key, await response.text());
        }));
        preset.onchange = select;
        field("reset-lab").onclick = () => {
            graph.value = samples.get("host");
            select();
        };
        apply.onclick = () => {
            graph.value = result.textContent;
            preset.value = "inspect";
            select();
        };
        graph.oninput = pattern.oninput = clearRun;
        run.onclick = evaluate;
        graph.value = samples.get("host");
        select();
        evaluate();
    }
    start().catch(error => {
        fail(error);
        run.disabled = true;
    });
})();
