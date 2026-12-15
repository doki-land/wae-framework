/**
 * Runtime checks for the shared value contract on the native addon.
 *
 * `wae native smoke` loads the staged addon, so the same numbers the WASM
 * sample verifies can be checked through the real Node-API boundary: wide
 * integers as `bigint`, byte views with a non-zero offset, optional fields,
 * explicit `null`, float special values and the rejection paths.
 */
import { BUILD_CODES, WaeBuildError } from './build-error.js';

/** The one sample the N-API side and the WASM sample share. */
export type WideSample = {
    id: bigint;
    delta?: bigint;
    note: string | null;
    payload: Uint8Array;
    ratio: number;
    precise: number;
    flags: number[];
    meta: { count: bigint; label?: string };
    /** Optional dictionary: own enumerable string keys only; `__proto__` is rejected. */
    tags?: Record<string, number>;
};

/** Addon surface used by the contract check. */
export type WideEchoAddon = {
    wideEcho?: (sample: Record<string, unknown>) => Record<string, unknown>;
};

const EXACT = 9_007_199_254_740_993n;

/** A fresh sample; `overrides` lets a case break exactly one field. */
function sample(overrides: Record<string, unknown> = {}): Record<string, unknown> {
    const base: Record<string, unknown> = {
        id: EXACT,
        delta: -2n,
        note: null,
        // Only the covered region may cross the boundary.
        payload: new Uint8Array([1, 2, 3, 4, 5]).subarray(1, 4),
        ratio: -0,
        precise: 1 / 3,
        flags: [0, 4_294_967_295],
        meta: { count: EXACT, label: 'nested' },
    };
    return { ...base, ...overrides };
}

function fail(platform: string, message: string): never {
    throw new WaeBuildError(BUILD_CODES.platformPackageInvalid, `wideEcho contract: ${message}`, { platform });
}

function same(platform: string, label: string, actual: unknown, expected: unknown): void {
    if (!Object.is(actual, expected)) {
        fail(platform, `${label}: expected ${String(expected)}, got ${String(actual)}`);
    }
}

/**
 * Check `wideEcho` when the addon exports it.
 *
 * @returns `'ok'` after a full round-trip, or `'not exported'` for addons that
 * only implement the minimal surface; callers report which one happened.
 */
export function checkWideEcho(addon: WideEchoAddon, platform: string): string {
    const wideEcho = addon.wideEcho;
    if (typeof wideEcho !== 'function') return 'not exported';

    const echoed = wideEcho(sample());
    same(platform, 'id type', typeof echoed.id, 'bigint');
    same(platform, 'id', echoed.id, EXACT);
    same(platform, 'delta', echoed.delta, -2n);
    same(platform, 'note', echoed.note, null);
    if (!(echoed.payload instanceof Uint8Array)) fail(platform, 'payload is not a Uint8Array');
    same(platform, 'payload length', (echoed.payload as Uint8Array).length, 3);
    same(platform, 'payload byte 0', (echoed.payload as Uint8Array)[0], 2);
    same(platform, 'payload byte 2', (echoed.payload as Uint8Array)[2], 4);
    same(platform, 'ratio negative zero', Object.is(echoed.ratio, -0), true);
    same(platform, 'precise f32 rounding', echoed.precise, Math.fround(1 / 3));
    same(platform, 'flags', JSON.stringify(echoed.flags), JSON.stringify([0, 4_294_967_295]));
    const meta = echoed.meta as { count?: unknown; label?: unknown } | undefined;
    same(platform, 'meta.count type', typeof meta?.count, 'bigint');
    same(platform, 'meta.count', meta?.count, EXACT);
    same(platform, 'meta.label', meta?.label, 'nested');

    // An omitted optional field stays absent instead of becoming null.
    const omitted = sample();
    delete omitted.delta;
    same(platform, 'delta omitted', 'delta' in wideEcho(omitted), false);

    // Both integer edges round-trip exactly: u64 at its maximum, i64 at both ends.
    const u64Max = 2n ** 64n - 1n;
    same(platform, 'u64 max', wideEcho(sample({ id: u64Max })).id, u64Max);
    const i64Min = -(2n ** 63n);
    const i64Max = 2n ** 63n - 1n;
    same(platform, 'i64 min', wideEcho(sample({ delta: i64Min })).delta, i64Min);
    same(platform, 'i64 max', wideEcho(sample({ delta: i64Max })).delta, i64Max);

    const cases: Array<[string, Record<string, unknown>]> = [
        ['id as number', { id: 2 }],
        ['id as string', { id: '2' }],
        ['id above u64', { id: 2n ** 64n }],
        ['id below u64', { id: -1n }],
        ['delta above i64', { delta: 2n ** 63n }],
        ['delta below i64', { delta: i64Min - 1n }],
        ['delta as null', { delta: null }],
        ['note as undefined', { note: undefined }],
        ['payload as array', { payload: [1, 2, 3] }],
        ['flags with a fraction', { flags: [1.5] }],
        ['meta without count', { meta: { label: 'nested' } }],
    ];
    for (const [label, overrides] of cases) {
        let accepted = false;
        try {
            wideEcho(sample(overrides));
            accepted = true;
        } catch {
            // The rejection itself is the expectation; the message is checked by
            // the shared Rust tests.
        }
        if (accepted) fail(platform, `accepted ${label}`);
    }
    return 'ok';
}
