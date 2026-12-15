// Node host for the shared WASM value contract.
//
// `wae wasm smoke` points WAE_WASM_PACKAGE at a wasm-pack output directory; a
// CLI argument or the crate's own `pkg` also work. The module is initialized
// from bytes so the host needs no HTTP server.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { runValueContract } from './contract-cases.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const dir = path.resolve(process.argv[2] ?? process.env.WAE_WASM_PACKAGE ?? path.join(here, '..', 'pkg'));

const metadata = JSON.parse(fs.readFileSync(path.join(dir, 'package.json'), 'utf8'));
const glue = path.join(dir, metadata.module ?? metadata.main);
const wasmFile = fs.readdirSync(dir).find((name) => name.endsWith('_bg.wasm'));
assert.ok(wasmFile, `no wasm payload in ${dir}`);

const module = await import(pathToFileURL(glue).href);
await module.default({ module_or_path: fs.readFileSync(path.join(dir, wasmFile)) });

console.log(runValueContract({
    version: () => module.waeContractVersion(),
    wideEcho: (value) => module.waeWideEcho(value),
    rejectPrefix: 'wasm/argument-invalid: ',
}, metadata.version));
