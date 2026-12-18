import {createTranslations, i18n} from '../../../frontend/language';
import en from './locales/en.json';
import ja from './locales/ja.json';

declare module 'i18next' {
    interface ResourceNamespaceMap {
        intiface: typeof en;
    }
}

i18n.addResourceBundle('en', 'intiface', en);
i18n.addResourceBundle('ja', 'intiface', ja);

export const {t, useTranslation} = createTranslations('intiface');
