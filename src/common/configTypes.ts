import {z} from 'zod';

/** Shared plugin-link envelope. Preserve fields owned by each plugin. */
export const outputLinkSchema = z.looseObject({
    kind: z.string(),
    plugin: z.string(),
    enabled: z.boolean().optional(),
});
export type OutputLink = z.infer<typeof outputLinkSchema>;
export type OutputLinkKind = OutputLink['kind'];

export const filterSchema = z.object({
    include: z.array(z.string()),
    exclude: z.array(z.string()),
});
export type OutputLinkFilter = z.infer<typeof filterSchema>;

export const linearActuatorSchema = z.object({
    maxv: z.number(),
    maxa: z.number(),
    durationMult: z.number(),
    restingPos: z.number(),
    restingTime: z.number(),
    min: z.number(),
    max: z.number(),
});
export type OutputLinearActuatorConfig = z.infer<typeof linearActuatorSchema>;

export function getDefaultLinearActuatorConfig(): OutputLinearActuatorConfig {
    return {
        maxv: 3,
        maxa: 20,
        durationMult: 1,
        restingPos: 0,
        restingTime: 3,
        min: 0,
        max: 1,
    };
}

export const scaleSchema = z.object({kind: z.literal('scale'), scale: z.number()});
const deadZoneSchema = z.object({kind: z.literal('deadZone'), level: z.number()});
export const modifierSchema = z.discriminatedUnion('kind', [scaleSchema, deadZoneSchema]);
export type InputScaleModifier = z.infer<typeof scaleSchema>;
export type InputDeadZoneModifier = z.infer<typeof deadZoneSchema>;
export type InputModifier = z.infer<typeof modifierSchema>;
export type InputModifierKind = InputModifier['kind'];

export interface OutputSettings {
    enabled?: boolean;
    linear?: Partial<OutputLinearActuatorConfig>;
}
