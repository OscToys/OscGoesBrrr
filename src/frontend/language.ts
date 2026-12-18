import {createInstance} from 'i18next';

export function resolveLanguage(preference: string | null, locale: string) {
    if (preference === 'ja' || preference === 'en') return preference;
    return /^ja(-|$)/i.test(locale) ? 'ja' : 'en';
}

export const languagePreference = typeof window === 'undefined' ? null : window.localStorage.getItem('language');
export const systemLanguage = resolveLanguage(null, typeof window === 'undefined' ? 'en' : window.navigator.language);
export const language = resolveLanguage(languagePreference, systemLanguage);

export function changeLanguage(value: string) {
    if (value === 'ja' || value === 'en') window.localStorage.setItem('language', value);
    else window.localStorage.removeItem('language');
    // Plugin labels and summaries are initialized when the renderer loads.
    window.location.reload();
}

// Plugin labels are translated at import time, so initialize synchronously.
export const i18n = createInstance();
void i18n.init({
    lng: language,
    fallbackLng: 'en',
    initAsync: false,
    resources: {},
    interpolation: {escapeValue: false},
});
