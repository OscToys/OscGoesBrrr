import {t} from './messages';
import type {FrontendPlugin} from '../../../frontend/plugins/Plugin';
import AudioHandler from './AudioHandler';
import {isAudioLink, LINK_KIND, PLUGIN_ID} from '../shared/config';

export default {
    id: PLUGIN_ID,
    get name() { return t('audio'); },
    Runtime: AudioHandler,
    links: [
        {
            plugin: PLUGIN_ID,
            kind: LINK_KIND,
            get label() { return t('systemAudio'); },
            order: 3,
            create: () => ({plugin: PLUGIN_ID, kind: LINK_KIND, mutators: []}),
            summary: () => '',
            modifiers: {
                kinds: ['scale'],
                get: link => isAudioLink(link) ? link.mutators : [],
                set: (link, modifiers) => isAudioLink(link) ? {
                    ...link,
                    mutators: modifiers.filter(modifier => modifier.kind === 'scale'),
                } : link,
            },
        },
    ],
} satisfies FrontendPlugin;
