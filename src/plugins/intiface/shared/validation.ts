import {intifaceConfigSchema, intifaceOutputSchema} from './config';
export {PLUGIN_ID as pluginId} from './config';

export function validateConfig(raw: unknown): void {
    intifaceConfigSchema.parse(raw);
}

export function validateOutput(raw: unknown): void {
    intifaceOutputSchema.parse(raw);
}
