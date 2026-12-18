import type {OutputLink} from '../../../common/configTypes';
import {isAudioLink, audioLinkSchema} from './config';
export {PLUGIN_ID as pluginId} from './config';

export default function validateLink(link: OutputLink): boolean {
    if (!isAudioLink(link)) return false;
    audioLinkSchema.parse(link);
    return true;
}
