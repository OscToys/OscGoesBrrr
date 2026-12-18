import assert from 'node:assert/strict';
import {createReadStream} from 'node:fs';
import {mkdtemp, readdir, readFile, rm, stat, writeFile} from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import {Readable} from 'node:stream';
import {test, type TestContext} from 'node:test';
import {getAppImagePath, prepareLinuxUpdate} from './linuxUpdate';

async function fixture(t: TestContext) {
    const dir = await mkdtemp(path.join(os.tmpdir(), 'ogb test-'));
    t.after(() => rm(dir, {recursive: true, force: true}));
    const current = path.join(dir, 'My OGB.AppImage');
    await writeFile(current, 'old', {mode: 0o755});
    return current;
}

test('only updates an AppImage running from its own mount', () => {
    const env = {APPIMAGE: '/home/me/OGB.AppImage', APPDIR: '/tmp/mount'};
    assert.equal(getAppImagePath(env, '/tmp/mount/ogb'), env.APPIMAGE);
    assert.equal(getAppImagePath(env, '/tmp/mount-other/ogb'), undefined);
    assert.equal(getAppImagePath(env, '/opt/ogb/ogb'), undefined);
    assert.equal(getAppImagePath({}, '/opt/ogb/ogb'), undefined);
});

test('replaces the AppImage only on install and relaunches its original path', async t => {
    const current = await fixture(t);
    const mode = (await stat(current)).mode;
    let launched: string | undefined;
    const update = await prepareLinuxUpdate(
        current,
        {size: 3, stream: () => Readable.from(['new'])},
        file => { launched = file; },
    );
    assert.equal(await readFile(current, 'utf8'), 'old');
    assert.equal(launched, undefined);
    update.install();
    assert.equal(launched, current);
    assert.equal(await readFile(current, 'utf8'), 'new');
    assert.equal((await stat(current)).mode, mode);
    assert.deepEqual(await readdir(path.dirname(current)), [path.basename(current)]);
});

test('short, oversized and discarded downloads leave the installed AppImage alone', async t => {
    const current = await fixture(t);
    const prepare = (data: string) => prepareLinuxUpdate(
        current,
        {size: 3, stream: () => Readable.from([data])},
        () => assert.fail('unexpected relaunch'),
    );
    await assert.rejects(prepare('ne'), /received 2/);
    await assert.rejects(prepare('new!'), /received 4/);
    const update = await prepare('new');
    update.discard();
    assert.equal(await readFile(current, 'utf8'), 'old');
    assert.deepEqual(await readdir(path.dirname(current)), [path.basename(current)]);
});

test('a failed rename keeps the original AppImage and skips relaunch', async t => {
    const current = await fixture(t);
    const update = await prepareLinuxUpdate(
        current,
        {size: 3, stream: () => Readable.from(['new'])},
        () => assert.fail('unexpected relaunch'),
    );
    update.discard();
    assert.throws(update.install, {code: 'ENOENT'});
    assert.equal(await readFile(current, 'utf8'), 'old');
});

const artifact = process.env['OGB_TEST_APPIMAGE'];
test('stages the packaged Linux release', {skip: !artifact}, async t => {
    assert.ok(artifact);
    const current = await fixture(t);
    const update = await prepareLinuxUpdate(
        current,
        {size: (await stat(artifact)).size, stream: () => createReadStream(artifact)},
        () => {},
    );
    update.install();
    assert.equal((await stat(current)).size, (await stat(artifact)).size);
    if (process.platform === 'linux') assert.ok((await stat(current)).mode & 0o100);
});
