import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';
import {createReadStream, existsSync} from 'node:fs';
import {mkdir, mkdtemp, readdir, rm, stat, writeFile} from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import {Readable} from 'node:stream';
import {test, type TestContext} from 'node:test';
import {macUpdateKey, prepareMacUpdate, swapMacApp} from './macUpdate';

async function workspace(t: TestContext) {
    const dir = await mkdtemp(path.join(os.tmpdir(), 'ogb test-'));
    t.after(() => rm(dir, {recursive: true, force: true}));
    return dir;
}

test('selects the native Mac download even under Rosetta', () => {
    assert.equal(macUpdateKey('arm64'), 'macArm64Zip');
    assert.equal(macUpdateKey('x64'), 'macX64Zip');
    assert.equal(macUpdateKey('x64', true), 'macArm64Zip');
    assert.equal(macUpdateKey('ia32'), undefined);
});

test('cleans staging after an interrupted download', async t => {
    const dir = await workspace(t);
    async function* interrupted() {
        yield 'partial archive';
        throw new Error('download interrupted');
    }
    await assert.rejects(
        prepareMacUpdate(
            path.join(dir, 'OscGoesBrrr.app'),
            {size: 100, stream: () => Readable.from(interrupted())},
        ),
        /download interrupted/,
    );
    assert.deepEqual(await readdir(dir), []);
});

test('rejects a size mismatch before extracting the Mac archive', async t => {
    const dir = await workspace(t);
    await assert.rejects(
        prepareMacUpdate(path.join(dir, 'OscGoesBrrr.app'), {
            size: 100,
            stream: () => Readable.from(['partial']),
        }),
        /received 7/,
    );
    assert.deepEqual(await readdir(dir), []);
});

test('quitting mid-download removes the partial Mac update', async t => {
    const dir = await workspace(t);
    const script = `
        import {Readable} from 'node:stream';
        import {prepareMacUpdate} from './src/main/updater/macUpdate.ts';
        async function* download() {
            yield 'partial archive';
            await new Promise(() => {});
        }
        prepareMacUpdate(process.argv[1], {size: 100, stream: () => Readable.from(download())});
    `;
    const args = [
        '--import',
        'tsx',
        '--input-type=module',
        '-e',
        script,
        path.join(dir, 'OscGoesBrrr.app'),
    ];
    const result = spawnSync(process.execPath, args, {encoding: 'utf8'});
    assert.equal(result.status, 0, result.stderr);
    assert.deepEqual(await readdir(dir), []);
});

const shell = process.env['OGB_TEST_SH'] ?? '/bin/sh';
for (const success of [true, false]) {
    const name = success ? 'installs the new bundle' : 'restores the old bundle on launch failure';
    test(name, {skip: !existsSync(shell)}, async t => {
        const dir = await workspace(t);
        const current = "OGB's $App.app";
        await mkdir(path.join(dir, current));
        await writeFile(path.join(dir, current, 'old'), '');
        await mkdir(path.join(dir, 'stage/OscGoesBrrr.app'), {recursive: true});
        await writeFile(path.join(dir, 'stage/OscGoesBrrr.app/new'), '');
        const args = [
            '-c',
            swapMacApp,
            'ogb-update',
            '2147483647',
            current,
            'stage',
            success ? 'true' : 'false',
        ];
        const result = spawnSync(shell, args, {cwd: dir, encoding: 'utf8'});
        assert.equal(result.status, success ? 0 : 1, result.stderr);
        assert.deepEqual(await readdir(dir), [current]);
        assert.deepEqual(await readdir(path.join(dir, current)), [success ? 'new' : 'old']);
    });
}

const version = process.env['OGB_TEST_VERSION'];
test('stages the packaged Mac release', {skip: !version}, async t => {
    assert.ok(version);
    const dir = await workspace(t);
    const zip = `dist/OscGoesBrrr-macos-${process.arch}-${version}.zip`;
    const update = await prepareMacUpdate(
        path.join(dir, 'OscGoesBrrr.app'),
        {size: (await stat(zip)).size, stream: () => createReadStream(zip)},
    );
    update.discard();
    assert.deepEqual(await readdir(dir), []);
});
