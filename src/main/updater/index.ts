import {app} from 'electron';
import path from 'node:path';
import {Service} from 'typedi';
import type {AvailableUpdateInfo} from '../../common/ipcContract';
import {handleIpc} from '../ipc';
import ConfigService from '../services/ConfigService';
import type {Config} from '../../common/application/configTypes';
import {getPortableExecutablePath} from '../portableData';
import {getAppImagePath, prepareLinuxUpdate} from './linuxUpdate';
import {macUpdateKey, prepareMacUpdate} from './macUpdate';
import {manifestUrl, selectUpdate, updateHttp} from './manifest';
import {prepareWindowsUpdate} from './windowsUpdate';

@Service()
export default class Updater {
    private availableUpdate?: AvailableUpdateInfo;
    private pendingInstallAction?: () => void;
    private launchBeforeWindowClose?: () => void;

    constructor(config: ConfigService) {
        handleIpc('updater:install', async () => {
            await this.installAvailableUpdate();
        });
        let current: Config['releaseChannel'];
        let check: AbortController | undefined;
        config.on('changed', ({releaseChannel}, error) => {
            if (error || (check && current === releaseChannel)) return;
            current = releaseChannel;
            check?.abort();
            check = new AbortController();
            void this.checkAndNotify(current, check.signal);
        });
    }

    getAvailableUpdate() {
        return this.availableUpdate;
    }

    private async checkAndNotify(channel: Config['releaseChannel'], signal: AbortSignal) {
        try {
            await this.checkAndNotifyUnsafe(channel, signal);
        } catch(e) {
            if (signal.aborted) return;
            console.log("Update failed", e);
            this.availableUpdate = {
                status: 'error',
            };
        }
    }
    private async checkAndNotifyUnsafe(channel: Config['releaseChannel'], signal: AbortSignal) {
        console.log("Checking for updates ...");

        this.availableUpdate = undefined;
        this.pendingInstallAction = undefined;
        if (!app.isPackaged) return;

        const portable = getPortableExecutablePath();
        const image = getAppImagePath(process.env, process.execPath);
        let key: string | undefined;
        const rosetta = process.platform === 'darwin' && process.arch === 'x64' &&
            app.runningUnderARM64Translation;
        if (process.platform === 'win32' && process.arch === 'x64') {
            key = portable !== undefined ? 'windowsX64Portable' : 'windowsX64Setup';
        } else if (process.platform === 'darwin') {
            key = macUpdateKey(process.arch, rosetta);
        } else if (process.platform === 'linux' && process.arch === 'x64') {
            key = image ? 'linuxX64AppImage' : 'linuxX64Rpm';
        }

        const installed = app.getVersion();
        const json = await updateHttp(manifestUrl(installed), {signal}).json();
        if (signal.aborted) return;
        const release = selectUpdate(
            json,
            installed,
            key,
            rosetta,
            channel,
        );
        if (!release) return;

        const manual: AvailableUpdateInfo = {
            version: release.version,
            downloadUrl: release.link,
            status: 'download',
        };
        this.availableUpdate = manual;
        if (!release.download || key === 'linuxX64Rpm') return;

        this.availableUpdate = {...manual, status: 'downloading'};
        const {url, size} = release.download;
        const download = {size, stream: () => updateHttp.stream(url, {signal})};
        try {
            let update;
            if (process.platform === 'win32') {
                update = await prepareWindowsUpdate(portable, download);
            } else if (process.platform === 'linux' && image) {
                update = await prepareLinuxUpdate(image, download);
            } else {
                update = await prepareMacUpdate(path.resolve(process.execPath, '../../..'), download);
            }
            if (signal.aborted) {
                update.discard();
                return;
            }
            app.once('quit', update.discard);
            const cancel = () => {
                app.off('quit', update.discard);
                update.discard();
            };
            signal.addEventListener('abort', cancel, {once: true});
            this.pendingInstallAction = () => {
                if (signal.aborted) return;
                update.install();
                signal.removeEventListener('abort', cancel);
                app.off('quit', update.discard);
            };
            this.availableUpdate = {...manual, status: 'installIpc'};
        } catch (error) {
            if (signal.aborted) return;
            console.log('Update preparation failed', error);
            this.availableUpdate = manual;
        }
    }

    async installAvailableUpdate() {
        if (!this.pendingInstallAction) {
            throw new Error("Update is not ready to install yet");
        }
        // Launch setup while OGB still owns the foreground window.
        if (process.platform === 'win32') {
            this.launchBeforeWindowClose = this.pendingInstallAction;
        } else {
            app.once('will-quit', this.pendingInstallAction);
        }
        this.pendingInstallAction = undefined;
        app.quit();
    }

    afterShutdownFlush() {
        const launch = this.launchBeforeWindowClose;
        this.launchBeforeWindowClose = undefined;
        launch?.();
    }
}
