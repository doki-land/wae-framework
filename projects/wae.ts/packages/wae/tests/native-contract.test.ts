import test from 'node:test';
import assert from 'node:assert/strict';
import { checkWideEcho, type WideEchoAddon } from '../src/native-contract.ts';
import { WaeBuildError } from '../src/build-error.ts';

/** A fake addon with the same rejection rules as the real one. */
function strictAddon(): WideEchoAddon {
    return {
        wideEcho: (sample) => {
            if (typeof sample.id !== 'bigint') throw new Error('id must be a bigint');
            if (sample.id < 0n || sample.id > 2n ** 64n - 1n) throw new Error('id is out of the u64 range');
            if ('delta' in sample && sample.delta !== undefined) {
                if (typeof sample.delta !== 'bigint') throw new Error('delta must be a bigint');
                if (sample.delta < -(2n ** 63n) || sample.delta > 2n ** 63n - 1n) {
                    throw new Error('delta is out of the i64 range');
                }
            }
            if (sample.note !== null && typeof sample.note !== 'string') throw new Error('note must be null or a string');
            if (!(sample.payload instanceof Uint8Array)) throw new Error('payload must be a Uint8Array');
            const flags = sample.flags;
            if (!Array.isArray(flags) || flags.some((item) => typeof item !== 'number' || !Number.isInteger(item))) {
                throw new Error('flags must be finite integers');
            }
            const meta = sample.meta as { count?: unknown } | undefined;
            if (typeof meta?.count !== 'bigint') throw new Error('meta.count must be a bigint');
            // The `precise` field is f32 on the Rust side, so it rounds once.
            return { ...sample, precise: Math.fround(sample.precise as number) };
        },
    };
}

test('`checkWideEcho` accepts an addon that keeps the shared contract', () => {
    assert.equal(checkWideEcho(strictAddon(), 'linux-x64'), 'ok');
});

test('`checkWideEcho` reports an addon without the sample export', () => {
    assert.equal(checkWideEcho({}, 'linux-x64'), 'not exported');
});

test('`checkWideEcho` rejects an addon that narrows wide integers', () => {
    const addon: WideEchoAddon = {
        wideEcho: (sample) => ({ ...sample, id: Number(sample.id) }),
    };
    assert.throws(
        () => checkWideEcho(addon, 'linux-x64'),
        (error: unknown) => error instanceof WaeBuildError
            && error.code === 'build_platform_package_invalid'
            && /wideEcho contract: id type: expected bigint, got number/.test(error.message)
            && error.platform === 'linux-x64',
    );
});

test('`checkWideEcho` rejects an addon that copies the whole payload', () => {
    const addon: WideEchoAddon = {
        wideEcho: (sample) => ({ ...sample, payload: new Uint8Array([1, 2, 3, 4, 5]) }),
    };
    assert.throws(
        () => checkWideEcho(addon, 'win32-x64'),
        (error: unknown) => error instanceof WaeBuildError
            && /payload length: expected 3, got 5/.test(error.message),
    );
});

test('`checkWideEcho` rejects an addon that accepts invalid fields', () => {
    // Rounds f32 like the real boundary but never validates the input types.
    const addon: WideEchoAddon = {
        wideEcho: (sample) => ({ ...sample, precise: Math.fround(sample.precise as number) }),
    };
    assert.throws(
        () => checkWideEcho(addon, 'linux-x64'),
        (error: unknown) => error instanceof WaeBuildError
            && error.code === 'build_platform_package_invalid'
            && /accepted id as number/.test(error.message),
    );
});
