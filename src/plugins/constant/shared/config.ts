import {z} from 'zod';
import {type OutputLink, outputLinkSchema} from '../../../common/configTypes';
import {registerPluginConfiguration} from '../../../common/application/pluginConfiguration';

export const PLUGIN_ID = 'constant';

export const constantLinkSchema = outputLinkSchema.extend({
    kind: z.literal('constant'),
    level: z.number(),
});
export type OutputLinkConstant = z.infer<typeof constantLinkSchema>;
export const LINK_KIND = constantLinkSchema.shape.kind.value;

export function isConstantLink(link: OutputLink): link is OutputLinkConstant {
    return link.plugin === PLUGIN_ID && link.kind === LINK_KIND;
}

registerPluginConfiguration({
    id: PLUGIN_ID,
    order: 20,
    defaults: {version: 1},
    migrateLink: legacy => legacy['kind'] === LINK_KIND ? {...legacy, plugin: PLUGIN_ID} as OutputLinkConstant : undefined,
});
