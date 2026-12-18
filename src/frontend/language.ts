import {createInstance, type Namespace} from 'i18next';
import {createContext, useContext, useMemo} from 'react';

export function resolveLanguage(preference: string | null, locale: string) {
    if (preference === 'ja' || preference === 'en') return preference;
    return /^ja(-|$)/i.test(locale) ? 'ja' : 'en';
}

export let languagePreference = typeof window === 'undefined' ? null : window.localStorage.getItem('language');
export const systemLanguage = resolveLanguage(null, typeof window === 'undefined' ? 'en' : window.navigator.language);
export const LanguageContext = createContext<string>(systemLanguage);

export function createTranslations<Ns extends Namespace>(namespace: Ns) {
    function useTranslation() {
        const language = useContext(LanguageContext);
        return useMemo(() => i18n.getFixedT(language, namespace), [language]);
    }

    return {t: i18n.getFixedT(null, namespace), useTranslation};
}

export function changeLanguage(value: string) {
    languagePreference = value === 'ja' || value === 'en' ? value : null;
    if (languagePreference) window.localStorage.setItem('language', languagePreference);
    else window.localStorage.removeItem('language');
    void i18n.changeLanguage(resolveLanguage(languagePreference, systemLanguage));
}

export const i18n = createInstance();
void i18n.init({
    lng: resolveLanguage(languagePreference, systemLanguage),
    fallbackLng: 'en',
    initAsync: false,
    resources: {},
    interpolation: {escapeValue: false},
});
