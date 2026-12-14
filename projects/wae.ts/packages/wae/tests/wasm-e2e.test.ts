import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { buildCli } from '../src/cli.ts';

const here = path.dirname(fileURLToPath(import.meta.url));
const crate = path.resolve(here, '../../../../wae.rs/crates/wae-wasm-sample').replaceAll('\\', '/');
const contract = path.join(crate, 'tests', 'contract.mjs');

function hasWasmPack(): boolean {
    return spawnSync('wasm-pack', ['--version'], { stdio: 'ignore' }).status === 0;
}

test('`wasm build` and `wasm smoke` run the shared value contract', async () => {
    assert.equal(hasWasmPack(), true, 'wasm-pack is required; the WASM job installs a pinned version instead of skipping');
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'wae-wasm-e2e-')).replaceAll('\\', '/');
    fs.writeFileSync(
        path.join(root, 'wae.config.ts'),
        `
export default defineConfig({
    wasm: {
        dir: '${crate}',
        outName: 'wae_wasm_sample',
        outDir: '${root}/pkg',
        target: 'web',
        stage: '${root}/staged',
        smoke: '${contract.replaceAll('\\', '/')}',
    },
});
`,
    );
    try {
        assert.equal(await buildCli().parse(['wasm', 'build', '--project', root]), 0);
        // The staging copy is what ships; the smoke runs the crate's own contract
        // cases against the built package and fails on any conversion drift.
        assert.equal(fs.existsSync(path.join(root, 'staged', 'wae_wasm_sample_bg.wasm')), true);
        assert.equal(await buildCli().parse(['wasm', 'smoke', '--project', root]), 0);
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});
