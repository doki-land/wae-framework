// The shared WASM value contract: one set of cases for every host.
//
// A host loads its binding and passes an adapter here. The Node WASM host
// initializes from bytes in `contract.mjs`; `browser/contract.mjs` lets the
// glue fetch the package over HTTP; `native.mjs` runs the same cases through
// the real N-API addon. All three must reach the same decision and the same
// field paths.
//
// The helpers below are tiny on purpose: the browser host has no bundler, so
// the cases cannot import `node:assert`.

const exact = 9_007_199_254_740_993n;

function fail(message) {
    throw new Error(message);
}

function equal(actual, expected, label) {
    if (!Object.is(actual, expected)) {
        fail(`${label}: expected ${String(expected)}, got ${String(actual)}`);
    }
}

/** Structural comparison with sorted object keys, so dictionary order cannot flake. */
function equalDeep(actual, expected, label) {
    if (actual instanceof Uint8Array || expected instanceof Uint8Array) {
        if (!(actual instanceof Uint8Array) || !(expected instanceof Uint8Array)) fail(`${label}: byte view mismatch`);
        if (actual.length !== expected.length) fail(`${label}: length ${actual.length} != ${expected.length}`);
        expected.forEach((byte, index) => equal(actual[index], byte, `${label}[${index}]`));
        return;
    }
    if (Array.isArray(actual) || Array.isArray(expected)) {
        if (!Array.isArray(actual) || !Array.isArray(expected)) fail(`${label}: array mismatch`);
        if (actual.length !== expected.length) fail(`${label}: length ${actual.length} != ${expected.length}`);
        expected.forEach((item, index) => equalDeep(actual[index], item, `${label}[${index}]`));
        return;
    }
    if (actual !== null && expected !== null && typeof actual === 'object' && typeof expected === 'object') {
        const actualKeys = Object.keys(actual).sort();
        const expectedKeys = Object.keys(expected).sort();
        equal(actualKeys.length, expectedKeys.length, `${label}: key count`);
        expectedKeys.forEach((key, index) => equal(actualKeys[index], key, `${label}: key[${index}]`));
        expectedKeys.forEach((key) => equalDeep(actual[key], expected[key], `${label}.${key}`));
        return;
    }
    equal(actual, expected, label);
}

/**
 * Expect a rejection whose text starts with the host prefix and matches the
 * frozen field path.
 */
function expectRejected(host, run, pattern, label) {
    try {
        run();
    } catch (error) {
        // Hosts throw either an `Error` (N-API) or a plain string (wasm-bindgen).
        const text = error instanceof Error ? error.message : String(error);
        if (!text.startsWith(host.rejectPrefix)) fail(`${label}: wrong prefix in ${text}`);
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
        tags: { alpha: 1, omega: 4_294_967_295 },
        ...overrides,
    };
}

/** `id` comes only from the prototype; every other field is an own property. */
function inheritedSample() {
    const value = sample();
    delete value.id;
    return Object.assign(Object.create({ id: exact }), value);
}

/**
 * Run the shared cases against one initialized host.
 *
 * @param {{ version(): string, wideEcho(value: object): object, rejectPrefix: string }} host
 * @param {string} expectedVersion the built package version, read from the
 *   generated `package.json` so a release bump does not need a test edit
 * @returns {string} a one-line summary for the host to print.
 */
export function runValueContract(host, expectedVersion) {
    equal(host.version(), expectedVersion, 'version');

    // 2^53+1 and a nested u64 stay exact bigints in both directions.
    const echoed = host.wideEcho(sample());
    equal(typeof echoed.id, 'bigint', 'id type');
    equal(echoed.id, exact, 'id');
    equal(typeof echoed.delta, 'bigint', 'delta type');
    equal(echoed.delta, -2n, 'delta');
    equal(typeof echoed.meta.count, 'bigint', 'meta.count type');
    equal(echoed.meta.count, exact, 'meta.count');
    equal(echoed.meta.label, 'nested', 'meta.label');
    equalDeep(echoed.tags, { alpha: 1, omega: 4_294_967_295 }, 'tags');

    // Explicit null and the byte view survive; only the covered region is copied.
    equal(echoed.note, null, 'note');
    if (!(echoed.payload instanceof Uint8Array)) fail('payload: expected a Uint8Array');
    if (echoed.payload.byteOffset !== 0) fail('payload: the reply must own its storage');
    equalDeep([...echoed.payload], [2, 3, 4], 'payload bytes');

    // Floats keep their special values, and f32 follows Rust rounding.
    if (!Object.is(echoed.ratio, -0)) fail('ratio: expected negative zero');
    equal(echoed.precise, Math.fround(1 / 3), 'precise');
    if (!Number.isNaN(host.wideEcho(sample({ ratio: Number.NaN })).ratio)) fail('ratio: expected NaN');
    equal(host.wideEcho(sample({ ratio: Number.POSITIVE_INFINITY })).ratio, Number.POSITIVE_INFINITY, 'ratio: infinity');

    // An omitted optional field is absent from the echo, like the N-API sample.
    const omitted = sample();
    delete omitted.delta;
    equal('delta' in host.wideEcho(omitted), false, 'delta omitted');
    const noTags = sample();
    delete noTags.tags;
    equal('tags' in host.wideEcho(noTags), false, 'tags omitted');

    // Frozen object edges: missing, undefined, null, prototypes, dictionaries,
    // unknown fields and nested paths behave the same on every host.
    equal(host.wideEcho(inheritedSample()).id, exact, 'prototype-inherited id');
    const nullPrototype = sample();
    const bare = Object.create(null);
    for (const key of Object.keys(nullPrototype)) bare[key] = nullPrototype[key];
    equal(host.wideEcho(bare).id, exact, 'null-prototype sample');
    const nullPrototypeTags = Object.assign(Object.create(null), { alpha: 1 });
    equalDeep(host.wideEcho(sample({ tags: nullPrototypeTags })).tags, { alpha: 1 }, 'null-prototype dictionary');
    const unknown = host.wideEcho({ ...sample(), extra: { nested: true } });
    equal('extra' in unknown, false, 'unknown fields are ignored');
    // A lone UTF-16 surrogate cannot be represented in UTF-8; both hosts replace it.
    equal(host.wideEcho(sample({ note: '\uD800' })).note, '\uFFFD', 'lone surrogate');

    const missingId = sample();
    delete missingId.id;
    expectRejected(host, () => host.wideEcho(missingId), /field `id`/, 'missing id');
    expectRejected(host, () => host.wideEcho(sample({ delta: null })), /field `delta`: .*use Nullable/, 'delta null');
    expectRejected(host, () => host.wideEcho(sample({ note: undefined })), /field `note`: expected null or a value/, 'note undefined');

    // Rejections happen before any narrowing: numbers, strings, null, fractions.
    expectRejected(host, () => host.wideEcho(sample({ id: 2 })), /field `id`: expected bigint/, 'id number');
    expectRejected(host, () => host.wideEcho(sample({ id: '2' })), /field `id`: expected bigint/, 'id string');
    expectRejected(host, () => host.wideEcho(sample({ id: 2n ** 64n })), /field `id`: .*u64 range/, 'id range');
    expectRejected(host, () => host.wideEcho(sample({ payload: [1, 2, 3] })), /field `payload`: expected Uint8Array/, 'payload array');
    expectRejected(host, () => host.wideEcho(sample({ flags: [1.5] })), /field `flags`: index 0: expected u32 to be a finite integer/, 'flags fraction');
    expectRejected(host, () => host.wideEcho(sample({ flags: [0, , 2] })), /field `flags`: index 1: expected u32/, 'flags sparse');
    expectRejected(host, () => host.wideEcho(sample({ meta: { label: 'nested' } })), /field `meta`: field `count`: expected bigint/, 'meta count');
    expectRejected(host, () => host.wideEcho(sample({ meta: { count: 2 } })), /field `meta`: field `count`: expected bigint, got number/, 'nested path');
    expectRejected(host, () => host.wideEcho(sample({ tags: ['alpha'] })), /field `tags`: expected object/, 'tags array');
    expectRejected(host, () => host.wideEcho(sample({ tags: { alpha: 'one' } })), /field `tags`: key `alpha`: expected u32/, 'dictionary value');
    expectRejected(
        host,
        () => host.wideEcho(sample({ tags: { ['__proto__']: 9 } })),
        /field `tags`: dictionary key `__proto__` is reserved/,
        'dictionary __proto__',
    );

    // A request object must be a plain object: null, strings, arrays and a
    // nested null object all report the same frozen wording on every host.
    expectRejected(host, () => host.wideEcho(null), /expected object, got null/, 'null request');
    expectRejected(host, () => host.wideEcho('x'), /expected object, got string/, 'string request');
    expectRejected(host, () => host.wideEcho([]), /expected object, got array/, 'array request');
    expectRejected(host, () => host.wideEcho(sample({ meta: null })), /field `meta`: expected object, got null/, 'meta null');

    return `value contract ok (${echoed.id})`;
}
