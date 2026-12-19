import {spawn} from 'node:child_process';
import {renameSync, rmSync} from 'node:fs';
import {chmod, mkdtemp, stat} from 'node:fs/promises';
import path from 'node:path';
import {type Download, saveDownload} from './download';

export function getAppImagePath(env: NodeJS.ProcessEnv, executable: string) {
    const image = env['APPIMAGE'];
    const mount = env['APPDIR'];
    // An RPM launched by another AppImage can inherit its environment.
    if (!image || !path.posix.isAbsolute(image) || !mount) return;
    return executable.startsWith(path.posix.join(mount, '/')) ? image : undefined;
}

// Electron's app.relaunch() sets NoNewPrivs on its helper. The new AppImage inherits
// that flag, so fusermount can't gain the privileges it needs and reports a FUSE
// setup error even when the same file opens normally. Spawn our own helper instead.
// https://github.com/electron/electron/issues/55528
function relaunchAppImage(image: string) {
    const args = [
        '-c',
        `
            while kill -0 "$1" 2>/dev/null; do sleep 0.1; done
            shift
            exec "$@"
        `,
        'ogb-update',
        String(process.pid),
        image,
        ...process.argv.slice(1),
    ];
    // Wait for the old instance to release its lock, outside its temporary mount.
    const helper = spawn('/bin/sh', args, {detached: true, stdio: 'ignore', cwd: '/'});
    helper.unref();
}

export async function prepareLinuxUpdate(
    current: string,
    download: Download,
    relaunch: (execPath: string) => void = relaunchAppImage,
) {
    const original = await stat(current);
    const stage = await mkdtemp(path.join(path.dirname(current), '.ogb-update-'));
    const next = path.join(stage, 'update.AppImage');
    const discard = () => rmSync(stage, {recursive: true, force: true});
    // The user may quit while the download is still in progress.
    process.once('exit', discard);
    try {
        await saveDownload(download, next);
        await chmod(next, original.mode & 0o777);
        const install = () => {
            try {
                renameSync(next, current);
                relaunch(current);
            } finally {
                discard();
            }
        };
        return {install, discard};
    } catch (error) {
        discard();
        throw error;
    } finally {
        process.off('exit', discard);
    }
}
