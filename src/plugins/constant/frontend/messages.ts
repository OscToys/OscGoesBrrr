import {createTranslations, i18n} from '../../../frontend/language';
import en from './locales/en.json';
import ja from './locales/ja.json';

declare module 'i18next' {
    interface ResourceNamespaceMap {
        constant: typeof en;
    }
}

i18n.addResourceBundle('en', 'constant', en);
i18n.addResourceBundle('ja', 'constant', ja);

export const {t, useTranslation} = createTranslations('constant');
