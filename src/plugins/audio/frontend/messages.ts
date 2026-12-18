import {createTranslations, i18n} from '../../../frontend/language';
import en from './locales/en.json';
import ja from './locales/ja.json';

declare module 'i18next' {
    interface ResourceNamespaceMap {
        audio: typeof en;
    }
}

i18n.addResourceBundle('en', 'audio', en);
i18n.addResourceBundle('ja', 'audio', ja);

export const {t, useTranslation} = createTranslations('audio');
