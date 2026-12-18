import type {Draft} from 'immer';
import {z} from 'zod';
import {
    type Config,
    filterSchema,
    modifierSchema,
    type OutputLink,
    outputLinkSchema,
    pluginConfigSchema,
} from '../../../common/application/configTypes';
import {normalizeAddress} from '../../../common/normalizeAddress';
import {registerPluginConfiguration} from '../../../common/application/pluginConfiguration';

export const PLUGIN_ID = 'vrchat';

const interactionSchema = z.object({
    mode: z.enum(['off', 'movement', 'proximity']),
    self: z.boolean(),
    others: z.boolean(),
});
export type InteractionConfig = z.infer<typeof interactionSchema>;
export type InteractionMode = InteractionConfig['mode'];

export function createInteraction(self: boolean, others: boolean, mode: InteractionMode = 'movement'): InteractionConfig {
    return {mode: self || others ? mode : 'off', self, others: others || !self};
}

export function setInteractionParty(
    interaction: InteractionConfig,
    party: 'self' | 'others',
    enabled: boolean,
): InteractionConfig {
    const next = {...interaction, [party]: enabled};
    if (!next.self && !next.others) next[party === 'self' ? 'others' : 'self'] = true;
    return next;
}

const linkSchema = outputLinkSchema.extend({mutators: z.array(modifierSchema)});
const zoneSchema = linkSchema.extend({filter: filterSchema, hands: interactionSchema});
const spsSchema = zoneSchema.extend({plugs: interactionSchema, sockets: interactionSchema});
const plugSchema = spsSchema.extend({kind: z.literal('vrchat.sps.plug')});
const socketSchema = spsSchema.extend({kind: z.literal('vrchat.sps.socket')});
const touchSchema = zoneSchema.extend({kind: z.literal('vrchat.sps.touch')});
const parameterSchema = linkSchema.extend({
    kind: z.literal('vrchat.avatarParameter'),
    parameter: z.string(),
});
const zoneSchemas = [plugSchema, socketSchema, touchSchema] as const;
export const vrchatLinkSchema = z.discriminatedUnion('kind', [...zoneSchemas, parameterSchema]);
const linkKinds = new Set<string>(vrchatLinkSchema.options.map(schema => schema.shape.kind.value));
const zoneKinds = new Set<string>(zoneSchemas.map(schema => schema.shape.kind.value));
export type OutputLinkVrchatSpsPlug = z.infer<typeof plugSchema>;
export type OutputLinkVrchatSpsSocket = z.infer<typeof socketSchema>;
export type OutputLinkVrchatTouch = z.infer<typeof touchSchema>;
export type OutputLinkVrchatAvatarParameter = z.infer<typeof parameterSchema>;
export type VrchatLink = z.infer<typeof vrchatLinkSchema>;

export function isVrchatLink(link: OutputLink): link is VrchatLink {
    return link.plugin === PLUGIN_ID && linkKinds.has(link.kind);
}

export type ZoneLink = z.infer<typeof zoneSchemas[number]>;

export function isZoneLink(link: OutputLink): link is ZoneLink {
    return link.plugin === PLUGIN_ID && zoneKinds.has(link.kind);
}

export const vrchatConfigSchema = pluginConfigSchema.extend({
    useOscQuery: z.boolean(),
    maxLevelParam: z.string().optional(),
    oscProxy: z.array(z.string()),
    vrcConfigDir: z.string().optional(),
});
export type VrchatConfig = z.infer<typeof vrchatConfigSchema>;

export const defaultConfig: VrchatConfig = {version: 1, useOscQuery: true, oscProxy: []};

export function getSettings(config: Config): VrchatConfig {
    return config.plugins[PLUGIN_ID] as VrchatConfig;
}

export function getDefaultLinks(): ZoneLink[] {
    return [
        {
            plugin: PLUGIN_ID,
            kind: 'vrchat.sps.plug',
            filter: {include: [], exclude: []},
            hands: createInteraction(false, true),
            sockets: createInteraction(false, true, 'proximity'),
            plugs: createInteraction(false, true),
            mutators: [],
        },
        {
            plugin: PLUGIN_ID,
            kind: 'vrchat.sps.socket',
            filter: {include: [], exclude: []},
            hands: createInteraction(false, true),
            plugs: createInteraction(false, true, 'proximity'),
            sockets: createInteraction(false, true),
            mutators: [],
        },
        {
            plugin: PLUGIN_ID,
            kind: 'vrchat.sps.touch',
            filter: {include: [], exclude: []},
            hands: createInteraction(false, true),
            mutators: [],
        },
    ];
}

export function normalizeConfig(draft: Draft<VrchatConfig>, source: 'load' | 'mutate'): void {
    draft.oscProxy = draft.oscProxy.map(target => {
        const normalized = normalizeAddress(target, 0, true) ?? '';
        if (normalized === 'localhost:9000' || normalized === 'localhost:9001') return '';
        return normalized;
    });
    if (source === 'load') draft.oscProxy = draft.oscProxy.filter(target => target !== '');
}

function migrateLink(legacy: Record<string, unknown>, version: number): VrchatLink | undefined {
    const link = {...legacy, plugin: PLUGIN_ID} as OutputLink;
    if (!isVrchatLink(link)) return undefined;
    if (version < 2 && isZoneLink(link)) {
        link['ownHands'] = link.kind === 'vrchat.sps.touch' ? false : link['touchSelf'];
        link['otherHands'] = link.kind === 'vrchat.sps.touch' ? true : link['touchOthers'];
        if (link.kind === 'vrchat.sps.plug') {
            link['mySockets'] = link['penSelf'];
            link['otherSockets'] = link['penOthers'];
            link['otherPlugs'] = link['frotOthers'];
        }
        if (link.kind === 'vrchat.sps.socket') {
            link['myPlugs'] = link['penSelf'];
            link['otherPlugs'] = link['penOthers'];
            link['otherSockets'] = link['frotOthers'];
        }
        for (const key of ['touchSelf', 'touchOthers', 'penSelf', 'penOthers', 'frotOthers']) delete link[key];
    }
    const motionBased = link.mutators.some(modifier => (modifier as {kind: string}).kind === 'motionBased');
    const readParty = (key: string) => {
        const value = link[key];
        if (typeof value !== 'boolean') throw new Error(`Invalid legacy interaction: ${key}`);
        delete link[key];
        return value;
    };
    if (isZoneLink(link)) {
        link.hands = createInteraction(readParty('ownHands'), readParty('otherHands'));
        const depthMode = motionBased ? 'movement' : 'proximity';
        if (link.kind === 'vrchat.sps.plug') {
            link.sockets = createInteraction(readParty('mySockets'), readParty('otherSockets'), depthMode);
            link.plugs = createInteraction(false, readParty('otherPlugs'));
        }
        if (link.kind === 'vrchat.sps.socket') {
            link.plugs = createInteraction(readParty('myPlugs'), readParty('otherPlugs'), depthMode);
            link.sockets = createInteraction(false, readParty('otherSockets'));
        }
    }
    // This modifier no longer exists, including on arbitrary avatar parameters.
    link.mutators = link.mutators.filter(modifier => (modifier as {kind: string}).kind !== 'motionBased');
    return link;
}

registerPluginConfiguration({
    id: PLUGIN_ID,
    defaults: {...defaultConfig},
    defaultLinks: getDefaultLinks,
    normalize: (draft, source) => normalizeConfig(draft as Draft<VrchatConfig>, source),
    migrateSettings: (legacy, version) => ({
        version: 1,
        useOscQuery: version < 3 ? true : legacy['useOscQuery'] as boolean,
        oscProxy: legacy['oscProxy'] as string[],
        ...(legacy['maxLevelParam'] !== undefined ? {maxLevelParam: legacy['maxLevelParam'] as string} : {}),
        ...(legacy['vrcConfigDir'] !== undefined ? {vrcConfigDir: legacy['vrcConfigDir'] as string} : {}),
    }),
    migrateLink,
});
