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

export async function prepareLinuxUpdate(
    current: string,
    download: Download,
    relaunch: (execPath: string) => void,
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
