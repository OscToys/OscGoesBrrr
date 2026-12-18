import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';
import {mkdtemp, readdir, rm} from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import {test} from 'node:test';

for (const scenario of ['interrupted', 'quit', 'discard', 'wrong size']) {
    test(`Windows update cleanup on ${scenario}`, async t => {
        const dir = await mkdtemp(path.join(os.tmpdir(), 'ogb test-'));
        t.after(() => rm(dir, {recursive: true, force: true}));
        // Isolate the temp directory and exercise the real process exit handler.
        const script = `
            import assert from 'node:assert/strict';
            import {Readable} from 'node:stream';
            import {prepareWindowsUpdate} from './src/main/updater/windowsUpdate.ts';
            const scenario = process.argv[1];
            async function* download() {
                yield 'partial executable';
                if (scenario === 'interrupted') throw new Error('interrupted');
                if (scenario === 'quit') await new Promise(() => {});
            }
            const pending = prepareWindowsUpdate(undefined, {
                size: scenario === 'wrong size' ? 1 : Buffer.byteLength('partial executable'),
                stream: () => Readable.from(download()),
            });
            if (scenario === 'wrong size') await assert.rejects(pending, /Expected 1 update bytes/);
            if (scenario === 'interrupted') await assert.rejects(pending, /interrupted/);
            if (scenario === 'discard') (await pending).discard();
        `;
        const args = [
            '--import',
            'tsx',
            '--input-type=module',
            '-e',
            script,
            scenario,
        ];
        const result = spawnSync(process.execPath, args, {
            encoding: 'utf8',
            env: {
                ...process.env,
                TMP: dir,
                TEMP: dir,
                TMPDIR: dir,
            },
        });
        assert.equal(result.status, 0, result.stderr);
        assert.deepEqual((await readdir(dir)).filter(file => file.startsWith('OGB-update-')), []);
    });
}
