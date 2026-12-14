// Shared WASM value-contract cases: the same record and the same rejections as
// the N-API `wideEcho` sample. `wae wasm smoke` points WAE_WASM_PACKAGE at a
// wasm-pack output directory; a CLI argument or the crate's own `pkg` also work.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const dir = path.resolve(process.argv[2] ?? process.env.WAE_WASM_PACKAGE ?? path.join(here, '..', 'pkg'));

const metadata = JSON.parse(fs.readFileSync(path.join(dir, 'package.json'), 'utf8'));
const glue = path.join(dir, metadata.module ?? metadata.main);
const wasmFile = fs.readdirSync(dir).find((name) => name.endsWith('_bg.wasm'));
assert.ok(wasmFile, `no wasm payload in ${dir}`);

const module = await import(pathToFileURL(glue).href);
await module.default({ module_or_path: fs.readFileSync(path.join(dir, wasmFile)) });

assert.equal(module.waeContractVersion(), '0.0.7');

const exact = 9_007_199_254_740_993n;

function sample(overrides = {}) {
    return {
        id: exact,
        delta: -2n,
        note: null,
        payload: new Uint8Array([1, 2, 3, 4, 5]).subarray(1, 4),
        ratio: -0,
        precise: 1 / 3,
        flags: [0, 4_294_967_295],
        meta: { count: exact, label: 'nested' },
        ...overrides,
    };
}

function rejects(overrides, pattern) {
    assert.throws(
        () => module.waeWideEcho(sample(overrides)),
        (error) => /^wasm\/argument-invalid: /.test(String(error)) && pattern.test(String(error)),
    );
}

// 2^53+1 and a nested u64 stay exact bigints in both directions.
const echoed = module.waeWideEcho(sample());
assert.equal(typeof echoed.id, 'bigint');
assert.equal(echoed.id, exact);
assert.equal(typeof echoed.delta, 'bigint');
assert.equal(echoed.delta, -2n);
assert.equal(typeof echoed.meta.count, 'bigint');
assert.equal(echoed.meta.count, exact);
assert.equal(echoed.meta.label, 'nested');

// Explicit null and the byte view survive; only the covered region is copied.
assert.equal(echoed.note, null);
assert.ok(echoed.payload instanceof Uint8Array);
assert.deepEqual([...echoed.payload], [2, 3, 4]);

// Floats keep their special values, and f32 follows Rust rounding.
assert.ok(Object.is(echoed.ratio, -0));
assert.equal(echoed.precise, Math.fround(1 / 3));
assert.ok(Number.isNaN(module.waeWideEcho(sample({ ratio: Number.NaN })).ratio));
assert.equal(module.waeWideEcho(sample({ ratio: Number.POSITIVE_INFINITY })).ratio, Number.POSITIVE_INFINITY);

// An omitted optional field is absent from the echo, like the N-API sample.
const omitted = sample();
delete omitted.delta;
assert.equal('delta' in module.waeWideEcho(omitted), false);

// Rejections happen before any narrowing: numbers, strings, null and fractions.
rejects({ id: 2 }, /id: expected bigint/);
rejects({ id: '2' }, /id: expected bigint/);
rejects({ id: 2n ** 64n }, /id: expected a bigint in the u64 range/);
rejects({ delta: null }, /delta: .*use Nullable/);
rejects({ note: undefined }, /note: expected null or a value/);
rejects({ payload: [1, 2, 3] }, /payload: expected Uint8Array/);
rejects({ flags: [1.5] }, /flags: expected u32 to be a finite integer/);
rejects({ meta: { label: 'nested' } }, /meta: count: expected bigint/);

console.log('wasm value contract ok');
