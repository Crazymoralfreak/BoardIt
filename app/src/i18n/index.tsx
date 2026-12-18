// The translation hook of the interface.

import { createContext, useContext, useMemo, type ReactNode } from "react";
import { setCurrentLanguage, translate, type Language, type TKey, type TParams } from "./translate";

export type { Language, TKey } from "./translate";

export interface Translator {
  language: Language;
  /** Static, compile-time checked key. */
  t: (key: TKey, params?: TParams) => string;
  /** Key built at run time, e.g. from a state. */
  td: (key: string, params?: TParams, fallback?: string) => string;
}

function createTranslator(language: Language): Translator {
  return {
    language,
    t: (key, params) => translate(language, key, params),
    td: (key, params, fallback) => translate(language, key, params, fallback),
  };
}

const I18nContext = createContext<Translator>(createTranslator("ru"));

export function I18nProvider({ language, children }: { language: Language; children: ReactNode }) {
  const translator = useMemo(() => {
    setCurrentLanguage(language);
    return createTranslator(language);
  }, [language]);
  return <I18nContext.Provider value={translator}>{children}</I18nContext.Provider>;
}

export function useT(): Translator {
  return useContext(I18nContext);
}
