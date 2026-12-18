import {z} from 'zod';
import {type OutputLink, outputLinkSchema, scaleSchema} from '../../../common/configTypes';
import {registerPluginConfiguration} from '../../../common/application/pluginConfiguration';

export const PLUGIN_ID = 'audio';

export const audioLinkSchema = outputLinkSchema.extend({
    kind: z.literal('systemAudio'),
    mutators: z.array(scaleSchema),
});
export type OutputLinkSystemAudio = z.infer<typeof audioLinkSchema>;
export const LINK_KIND = audioLinkSchema.shape.kind.value;

export function isAudioLink(link: OutputLink): link is OutputLinkSystemAudio {
    return link.plugin === PLUGIN_ID && link.kind === LINK_KIND;
}

registerPluginConfiguration({
    id: PLUGIN_ID,
    order: 10,
    defaults: {version: 1},
    migrateLink: legacy => legacy['kind'] === LINK_KIND ? {...legacy, plugin: PLUGIN_ID} as OutputLinkSystemAudio : undefined,
});
