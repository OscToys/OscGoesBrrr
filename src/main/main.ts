import 'reflect-metadata';
import './plugins/registerPlugins';
import 'source-map-support/register';
import {app, dialog} from 'electron';
import util from 'util';
import {Container} from 'typedi';
import Bridge from './bridge';
import Updater from './updater';
import {Plugin} from './plugins/Plugin';
import {collectPluginSettings} from './plugins/settingsState';
import PluginRuntime from './plugins/PluginRuntime';
import ConfigService from './services/ConfigService';
import BackendDataService from './services/BackendDataService';
import MainWindowService from './services/MainWindowService';
import LoggerService from './services/LoggerService';
import {handleIpc} from './ipc';
import {settingsSchema} from '../common/application/settingsValidation';
import {configurePortableDataPaths} from './portableData';

app.enableSandbox();

if (!app.requestSingleInstanceLock()) {
    app.exit();
    process.exit(0);
}
configurePortableDataPaths(app);
handleIpc('app:version', () => app.getVersion());

const updater = Container.get(Updater);
const configService = Container.get(ConfigService);
const backendDataService = Container.get(BackendDataService);
const mainWindowService = Container.get(MainWindowService);
const logger = Container.get(LoggerService);
const systemLogger = logger.get('system');
console.log = (...args) => systemLogger.log('LOG', util.format(...args));
console.warn = (...args) => systemLogger.log('WARN', util.format(...args));
console.error = (...args) => systemLogger.log('ERROR', util.format(...args));

const bridge = Container.get(Bridge);
const plugins = Container.getMany(Plugin.token);
const runtime = new PluginRuntime(plugins, {
    getConfig: () => configService.getCached(),
    getOutputConfigs: () => plugins.flatMap(plugin => Array.from(plugin.getOutputConfigs())),
    handleIpc,
    send: (channel, ...args) => mainWindowService.send(channel, ...args),
});
const pluginsReady = runtime.start().then(started => {
    if (started) bridge.start();
});
void pluginsReady.catch(error => console.error('Plugin startup failed', error));

function sendSaveErrors() {
    mainWindowService.send(
        'storage:changed',
        configService.getSaveError(),
        backendDataService.getSaveError(),
    );
}
configService.on('saveError', sendSaveErrors);
backendDataService.on('saveError', sendSaveErrors);
handleIpc('storage:request', sendSaveErrors);

async function flushStorage() {
    const results = await Promise.allSettled([configService.flush(), backendDataService.flush()]);
    return results.flatMap(result => result.status === 'rejected' ? [String(result.reason)] : []);
}
handleIpc('storage:retry', async () => {
    await flushStorage();
});

let quitting = false;
async function finishQuit() {
    while (true) {
        const errors = await flushStorage();
        if (!errors.length) break;
        const choice = dialog.showMessageBoxSync({
            type: 'warning',
            message: 'Some changes could not be saved.',
            detail: errors.join('\n'),
            buttons: ['Retry', 'Quit without saving'],
            cancelId: 0,
        });
        if (choice === 1) break;
    }
    updater.afterShutdownFlush();
    app.off('before-quit', beforeQuit);
    app.quit();
}
function beforeQuit(event: Electron.Event) {
    event.preventDefault();
    if (quitting) return;
    quitting = true;
    bridge.stop();
    try { runtime.stop(); } catch (error) { console.error('Plugin cleanup failed', error); }
    configService.beginShutdown();
    backendDataService.beginShutdown();
    void finishQuit();
}
app.on('before-quit', beforeQuit);

handleIpc('settings-state:request', async () => {
    try {
        await pluginsReady;
        await backendDataService.get();
        const loadError = backendDataService.getLoadError();
        if (loadError) throw new Error(loadError);
        const outputs = Array.from(bridge.getOutputs());
        const state = {
            ...await collectPluginSettings(plugins, outputs),
            updateAvailable: updater.getAvailableUpdate(),
        };
        mainWindowService.send('settings-state:changed', {
            ok: true,
            data: settingsSchema.parse(state),
        });
    } catch (error) {
        mainWindowService.send('settings-state:changed', {ok: false, error: String(error)});
    }
});

configService.startExternalWatch().catch(error => {
    console.error('Failed to start external config watch', error);
});

