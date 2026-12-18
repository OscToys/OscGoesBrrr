import {createTranslations, i18n} from '../../../frontend/language';
import en from './locales/en.json';
import ja from './locales/ja.json';

declare module 'i18next' {
    interface ResourceNamespaceMap {
        vrchat: typeof en;
    }
}

i18n.addResourceBundle('en', 'vrchat', en);
i18n.addResourceBundle('ja', 'vrchat', ja);

export const {t, useTranslation} = createTranslations('vrchat');
