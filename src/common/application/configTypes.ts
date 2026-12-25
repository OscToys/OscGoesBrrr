import {z} from 'zod';
import {outputLinkSchema} from '../configTypes';

export * from '../configTypes';
export {getDefaultLinks} from './configuration';

export const outputConfigSchema = z.looseObject({
    plugin: z.string(),
    id: z.string(),
    enabled: z.boolean().optional(),
    links: z.array(outputLinkSchema),
});
export type OutputConfig = z.infer<typeof outputConfigSchema>;

export const pluginConfigSchema = z.looseObject({version: z.number()});
export type PluginConfig = z.infer<typeof pluginConfigSchema>;

export const configSchema = z.looseObject({
    version: z.number(),
    releaseChannel: z.literal('beta').optional(),
    outputs: z.array(outputConfigSchema),
    plugins: z.record(z.string(), pluginConfigSchema),
});
export type Config = z.infer<typeof configSchema>;
