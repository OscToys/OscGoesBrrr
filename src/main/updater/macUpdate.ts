import {execFile, spawn} from 'node:child_process';
import {rmSync} from 'node:fs';
import {mkdtemp, unlink} from 'node:fs/promises';
import path from 'node:path';
import {promisify} from 'node:util';
import {type Download, saveDownload} from './download';

const run = promisify(execFile);

export function macUpdateKey(arch: string, rosetta = false) {
    if (arch === 'arm64' || rosetta) return 'macArm64Zip';
    if (arch === 'x64') return 'macX64Zip';
    return undefined;
}

// Keep the old bundle until Launch Services accepts the replacement.
// Pass paths as arguments so spaces and shell metacharacters are literal.
export const swapMacApp = `
    pid=$1
    current=$2
    stage=$3
    opener=$4
    tries=0
    while kill -0 "$pid" 2>/dev/null; do
        tries=$((tries + 1))
        [ "$tries" -lt 300 ] || exit 1
        sleep 0.1
    done
    mv "$current" "$stage/previous.app" || exit 1
    if mv "$stage/OscGoesBrrr.app" "$current"; then
        if "$opener" "$current"; then
            rm -rf "$stage"
            exit 0
        fi
        mv "$current" "$stage/failed.app" || exit 1
    fi
    mv "$stage/previous.app" "$current" || exit 1
    "$opener" "$current"
    rm -rf "$stage"
    exit 1
`;

export async function prepareMacUpdate(current: string, download: Download) {
    if (!current.endsWith('.app') || current.includes('/AppTranslocation/')) {
        throw new Error('Move OscGoesBrrr to a writable Applications folder to update');
    }
    // Staging beside the installed app keeps both renames on the same volume.
    const stage = await mkdtemp(path.join(path.dirname(current), '.ogb-update-'));
    const archive = path.join(stage, 'update.zip');
    const discard = () => rmSync(stage, {recursive: true, force: true});
    process.once('exit', discard);
    try {
        await saveDownload(download, archive);
        await run('/usr/bin/ditto', ['-x', '-k', archive, stage]);
        await unlink(archive);
        const install = () => {
            const args = [
                '-c',
                swapMacApp,
                'ogb-update',
                String(process.pid),
                current,
                stage,
                '/usr/bin/open',
            ];
            const helper = spawn('/bin/sh', args, {detached: true, stdio: 'ignore', cwd: '/'});
            helper.unref();
        };
        return {install, discard};
    } catch (error) {
        discard();
        throw error;
    } finally {
        process.off('exit', discard);
    }
}
