// Node host for the shared value contract, through the real N-API addon.
//
// The addon is the staged artifact for this host (`wae native build` writes it
// into the platform package), so the cases cover the same object edges as the
// Node WASM host and the browser host.
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { runValueContract } from './contract-cases.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(here, '..', '..', '..', '..', '..');
const key = `${process.platform}-${process.arch}`;
const addonPath = path.join(root, 'projects', 'wae.ts', 'platforms', `wae-${key}`, `wae.${key}.node`);

assert.ok(fs.existsSync(addonPath), `missing staged addon for ${key}: ${addonPath} (run \`wae native build\`)`);

const addon = createRequire(import.meta.url)(addonPath);
assert.equal(typeof addon.wideEcho, 'function', 'the addon does not export wideEcho');
assert.equal(typeof addon.version, 'function', 'the addon does not export version');

console.log(
    runValueContract(
        {
            version: () => addon.version(),
            wideEcho: (value) => addon.wideEcho(value),
            rejectPrefix: 'argument 0 (sample): ',
        },
        addon.version(),
    ),
);
