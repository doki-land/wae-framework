// Browser host for the shared WASM value contract.
//
// `tests/serve.mjs` serves the crate directory, so the page imports the built
// package over HTTP and the glue fetches `*_bg.wasm` itself. The status element
// carries the result for a human or a browser-driven check.
import init, * as wasm from '../../pkg/wae_wasm_sample.js';
import { runValueContract } from '../contract-cases.mjs';

const status = document.querySelector('#status');
const detail = document.querySelector('#detail');

try {
    await init();
    const metadata = await (await fetch('../../pkg/package.json')).json();
    status.textContent = runValueContract({
        version: () => wasm.waeContractVersion(),
        wideEcho: (value) => wasm.waeWideEcho(value),
        rejectPrefix: 'wasm/argument-invalid: ',
    }, metadata.version);
    status.dataset.status = 'ok';
} catch (error) {
    status.textContent = String(error);
    status.dataset.status = 'error';
    detail.textContent = error?.stack ?? '';
}
