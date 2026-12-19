import {app} from 'electron';
import path from 'node:path';
import {Service} from 'typedi';
import type {AvailableUpdateInfo} from '../../common/ipcContract';
import {handleIpc} from '../ipc';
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

    constructor() {
        handleIpc('updater:install', async () => {
            await this.installAvailableUpdate();
        });
        void this.checkAndNotify();
    }

    getAvailableUpdate() {
        return this.availableUpdate;
    }

    async checkAndNotify() {
        try {
            await this.checkAndNotifyUnsafe();
        } catch(e) {
            console.log("Update failed", e);
            this.availableUpdate = {
                status: 'error',
            };
        }
    }
    async checkAndNotifyUnsafe() {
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
        const json = await updateHttp(manifestUrl(installed)).json();
        const release = selectUpdate(json, installed, key, rosetta);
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
        const download = {size, stream: () => updateHttp.stream(url)};
        try {
            let update;
            if (process.platform === 'win32') {
                update = await prepareWindowsUpdate(portable, download);
            } else if (process.platform === 'linux' && image) {
                update = await prepareLinuxUpdate(
                    image,
                    download,
                    execPath => app.relaunch({execPath}),
                );
            } else {
                update = await prepareMacUpdate(path.resolve(process.execPath, '../../..'), download);
            }
            app.once('quit', update.discard);
            this.pendingInstallAction = () => {
                update.install();
                app.off('quit', update.discard);
            };
            this.availableUpdate = {...manual, status: 'installIpc'};
        } catch (error) {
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
