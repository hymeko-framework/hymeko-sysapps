import init, { query, rewrite } from "./pkg/sysapps.js";

self.onmessage = async ({ data }) => {
    try {
        await init();
        const execute = data.rewrite ? rewrite : query;
        self.postMessage({ output: execute(data.host, data.source) });
    } catch (error) {
        self.postMessage({ error: String(error) });
    }
};
