export type Language = 'pt-BR' | 'en-US' | 'es-ES';

export type LanguagePreference = Language | 'system';

export const LANGUAGE_KEY = 'cobblelauncher-language';

export function getLanguagePreference(): LanguagePreference {
  const saved = localStorage.getItem(LANGUAGE_KEY);

  switch (saved) {
    case 'pt-BR':
    case 'en-US':
    case 'es-ES':
    case 'system':
      return saved;

    default:
      return 'pt-BR';
  }
}

export function getCurrentLanguage(): Language {
  const preference = getLanguagePreference();

  if (preference !== 'system') {
    return preference;
  }

  const systemLanguage = navigator.language.toLowerCase();

  if (systemLanguage.startsWith('pt')) {
    return 'pt-BR';
  }

  if (systemLanguage.startsWith('es')) {
    return 'es-ES';
  }

  return 'en-US';
}

export function setLanguagePreference(
  language: LanguagePreference
): void {
  localStorage.setItem(LANGUAGE_KEY, language);
}