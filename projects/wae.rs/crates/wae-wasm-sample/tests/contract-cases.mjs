// The shared WASM value contract: one set of cases for every host.
//
// A host loads the generated module and passes its exports here. Node
// initializes from bytes in `contract.mjs`; `browser/contract.mjs` lets the
// glue fetch the package over HTTP. Both hosts must reach the same result.
//
// The helpers below are tiny on purpose: the browser host has no bundler, so the
// cases cannot import `node:assert`.

const exact = 9_007_199_254_740_993n;

function fail(message) {
    throw new Error(message);
}

function equal(actual, expected, label) {
    if (!Object.is(actual, expected)) {
        fail(`${label}: expected ${String(expected)}, got ${String(actual)}`);
    }
}

function deepEqual(actual, expected, label) {
    if (Array.isArray(actual) && Array.isArray(expected)) {
        if (actual.length !== expected.length) fail(`${label}: length ${actual.length} != ${expected.length}`);
        expected.forEach((item, index) => equal(actual[index], item, `${label}[${index}]`));
        return;
    }
    if (JSON.stringify(actual) !== JSON.stringify(expected)) {
        fail(`${label}: expected ${JSON.stringify(expected)}, got ${JSON.stringify(actual)}`);
    }
}

function expectRejected(run, pattern, label) {
    try {
        run();
    } catch (error) {
        const text = String(error);
        if (!text.startsWith('wasm/argument-invalid: ')) fail(`${label}: wrong prefix in ${text}`);
        const match = pattern.exec(text);
        if (match === null) fail(`${label}: ${text} does not match ${pattern}`);
        return text;
    }
    fail(`${label}: the call was accepted`);
}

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

/**
 * Run the shared cases against one initialized module.
 *
 * @param {{ waeContractVersion(): string, waeWideEcho(value: object): object }} api
 * @param {string} expectedVersion the built package version, read from the
 *   generated `package.json` so a release bump does not need a test edit
 * @returns {string} a one-line summary for the host to print.
 */
export function runValueContract(api, expectedVersion) {
    equal(api.waeContractVersion(), expectedVersion, 'version');

    // 2^53+1 and a nested u64 stay exact bigints in both directions.
    const echoed = api.waeWideEcho(sample());
    equal(typeof echoed.id, 'bigint', 'id type');
    equal(echoed.id, exact, 'id');
    equal(typeof echoed.delta, 'bigint', 'delta type');
    equal(echoed.delta, -2n, 'delta');
    equal(typeof echoed.meta.count, 'bigint', 'meta.count type');
    equal(echoed.meta.count, exact, 'meta.count');
    equal(echoed.meta.label, 'nested', 'meta.label');

    // Explicit null and the byte view survive; only the covered region is copied.
    equal(echoed.note, null, 'note');
    if (!(echoed.payload instanceof Uint8Array)) fail('payload: expected a Uint8Array');
    deepEqual([...echoed.payload], [2, 3, 4], 'payload bytes');

    // Floats keep their special values, and f32 follows Rust rounding.
    if (!Object.is(echoed.ratio, -0)) fail('ratio: expected negative zero');
    equal(echoed.precise, Math.fround(1 / 3), 'precise');
    if (!Number.isNaN(api.waeWideEcho(sample({ ratio: Number.NaN })).ratio)) fail('ratio: expected NaN');
    equal(api.waeWideEcho(sample({ ratio: Number.POSITIVE_INFINITY })).ratio, Number.POSITIVE_INFINITY, 'ratio: infinity');

    // An omitted optional field is absent from the echo, like the N-API sample.
    const omitted = sample();
    delete omitted.delta;
    equal('delta' in api.waeWideEcho(omitted), false, 'delta omitted');

    // Rejections happen before any narrowing: numbers, strings, null, fractions.
    expectRejected(() => api.waeWideEcho(sample({ id: 2 })), /id: expected bigint/, 'id number');
    expectRejected(() => api.waeWideEcho(sample({ id: '2' })), /id: expected bigint/, 'id string');
    expectRejected(() => api.waeWideEcho(sample({ id: 2n ** 64n })), /id: expected a bigint in the u64 range/, 'id range');
    expectRejected(() => api.waeWideEcho(sample({ delta: null })), /delta: .*use Nullable/, 'delta null');
    expectRejected(() => api.waeWideEcho(sample({ note: undefined })), /note: expected null or a value/, 'note undefined');
    expectRejected(() => api.waeWideEcho(sample({ payload: [1, 2, 3] })), /payload: expected Uint8Array/, 'payload array');
    expectRejected(() => api.waeWideEcho(sample({ flags: [1.5] })), /flags: expected u32 to be a finite integer/, 'flags fraction');
    expectRejected(() => api.waeWideEcho(sample({ meta: { label: 'nested' } })), /meta: count: expected bigint/, 'meta count');

    return `wasm value contract ok (${echoed.id})`;
}
