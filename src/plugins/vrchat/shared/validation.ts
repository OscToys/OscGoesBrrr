import type {OutputLink} from '../../../common/configTypes';
import {isVrchatLink, vrchatConfigSchema, vrchatLinkSchema} from './config';
export {PLUGIN_ID as pluginId} from './config';

export function validateConfig(raw: unknown): void {
    vrchatConfigSchema.parse(raw);
}

export default function validateLink(link: OutputLink): boolean {
    if (!isVrchatLink(link)) return false;
    vrchatLinkSchema.parse(link);
    return true;
}
