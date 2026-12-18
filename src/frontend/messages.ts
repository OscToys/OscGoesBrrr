import {createTranslations, i18n} from './language';
import en from './locales/en.json';
import ja from './locales/ja.json';

declare module 'i18next' {
    interface ResourceNamespaceMap {
        core: typeof en;
    }
}

i18n.addResourceBundle('en', 'core', en);
i18n.addResourceBundle('ja', 'core', ja);

export const {t, useTranslation} = createTranslations('core');
