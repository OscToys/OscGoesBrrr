import {app, BrowserWindow, nativeImage, shell} from "electron";
import path from "path";
import {Service} from "typedi";
import {IpcEventArgs, IpcEventChannel} from "../../common/application/ipcContract";
import iconDataUrl from '../../icons/ogb-logo.png?inline';

@Service()
export default class MainWindowService {
    private mainWindow?: BrowserWindow;

    constructor() {
        app.whenReady().then(() => {
            this.createOrFocus();
            app.on('activate', () => this.createOrFocus());
        }).then();
        app.on('second-instance', () => this.createOrFocus());
    }

    private get() {
        return this.mainWindow && !this.mainWindow.isDestroyed() ? this.mainWindow : undefined;
    }

    send<C extends IpcEventChannel>(channel: C, ...args: IpcEventArgs<C>) {
        const window = this.get();
        if (!window) return false;
        window.webContents.send(channel, ...args);
        return true;
    }

    private createOrFocus() {
        const existing = this.get();
        if (existing) {
            if (existing.isMinimized()) existing.restore();
            existing.focus();
            return existing;
        }

        const created = this.mainWindow = new BrowserWindow({
            width: 1024,
            height: 768,
            minWidth: 700,
            minHeight: 400,
            titleBarStyle: 'hidden',
            trafficLightPosition: process.platform === 'darwin' ? {x: 16, y: 16} : undefined,
            titleBarOverlay: {
                color: '#00000000',
                symbolColor: '#ffffff',
                height: 46,
            },
            webPreferences: {
                preload: path.join(app.getAppPath(), 'out/preload/index.cjs'),
            },
            icon: nativeImage.createFromDataURL(iconDataUrl),
            title: 'OscGoesBrrr'
        });
        created.setMenuBarVisibility(false);
        if (process.platform === 'win32' && process.argv.includes('--updated')) {
            created.moveTop();
            created.focus();
        }
        const rendererUrl = process.env['ELECTRON_RENDERER_URL'];
        if (rendererUrl) {
            created.loadURL(rendererUrl);
        } else {
            created.loadFile(path.join(app.getAppPath(), 'out/renderer/index.html'));
        }
        created.on('closed', () => this.mainWindow = undefined);
        created.on('page-title-updated', e => e.preventDefault());
        created.webContents.setWindowOpenHandler(details => {
            shell.openExternal(details.url);
            return {action: 'deny'};
        });
        return created;
    }
}
