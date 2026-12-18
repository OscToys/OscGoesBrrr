import {Service} from "typedi";
import '../../common/application/registerPlugins';
import {Config} from "../../common/application/configTypes";
import path from 'path';
import {app, shell} from 'electron';
import {applyPatches, freeze, type Draft} from "immer";
import {configEditSchema, type ConfigEdit, type ConfigEditResult} from '../../common/application/configEdits';
import AbstractJsonStateService, {type NormalizeSource} from "./AbstractJsonStateService";
import MainWindowService from "./MainWindowService";
import {handleIpc} from "../ipc";
import {getDefaultConfig, normalizePluginConfig, upgradeConfig} from "../../common/application/configuration";
import {parseConfig} from '../plugins/configValidation';

@Service()
export default class ConfigService extends AbstractJsonStateService<Config> {
    private static readonly DEFAULT_CONFIG = freeze(getDefaultConfig(), true);

    constructor(
        private readonly mainWindowService: MainWindowService,
    ) {
        super(
            path.join(app.getPath('userData'), 'config.json'),
            ConfigService.DEFAULT_CONFIG,
            parseConfig,
            upgradeConfig,
        );
        this.on('changed', (_data, _error, source) => {
            if (source === 'load') this.sendCurrentConfig();
        });
        this.on('saveError', error => {
            if (error) this.sendCurrentConfig();
        });
        this.registerIpcHandlers();
    }

    protected override normalizeDraft(draft: Draft<Config>, source: NormalizeSource): void {
        normalizePluginConfig(draft, source);
    }

    protected override getVersionKey(raw: unknown): string | undefined {
        if (raw === null || typeof raw !== 'object') return undefined;
        const config = raw as Partial<Config>;
        return JSON.stringify({
            version: config.version,
            plugins: Object.keys(config.plugins ?? {}).sort().map(id => [id, config.plugins?.[id]?.version]),
        });
    }

    private snapshot() {
        return {generation: this.loadGeneration, config: this.getCached()};
    }

    private sendCurrentConfig() {
        const loadError = this.getLoadError();
        if (loadError) this.mainWindowService.send('config:changed', {ok: false, error: loadError});
        else this.mainWindowService.send('config:changed', {ok: true, data: this.snapshot()});
    }

    private applyEdit(draft: Draft<Config>, {generation, patches}: ConfigEdit) {
        if (generation !== this.loadGeneration) {
            throw new Error('Settings changed. Review the updated settings and try again.');
        }
        applyPatches(draft, patches);
        parseConfig(draft);
    }

    private registerIpcHandlers() {
        handleIpc('config:request', async () => {
            await this.get();
            this.sendCurrentConfig();
        });

        handleIpc('config:edit', async (raw): Promise<ConfigEditResult> => {
            try {
                const corrections: ConfigEdit['patches'] = [];
                await this.mutate(
                    draft => this.applyEdit(draft, configEditSchema.parse(raw)),
                    patches => corrections.push(...patches),
                );
                return corrections.length ? {ok: true, corrections} : {ok: true};
            } catch (error) {
                return {
                    ok: false,
                    error: error instanceof Error ? error.message : String(error),
                    snapshot: this.snapshot(),
                };
            }
        });

        handleIpc('config:reset', async () => {
            await this.resetToDefaults();
        });

        handleIpc('config:reload', () => this.reloadAfterSaveFailure());

        handleIpc('config:open', async () => {
            await this.flush().catch(() => {}); // Keep the on-disk file accessible after a failed save.
            return await shell.openPath(this.savePath);
        });
    }
}
