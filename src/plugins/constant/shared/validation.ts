import type {OutputLink} from '../../../common/configTypes';
import {isConstantLink, constantLinkSchema} from './config';
export {PLUGIN_ID as pluginId} from './config';

export default function validateLink(link: OutputLink): boolean {
    if (!isConstantLink(link)) return false;
    constantLinkSchema.parse(link);
    return true;
}
