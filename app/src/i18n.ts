// Idioma de la interfaz. Cada texto lleva sus dos versiones en el sitio donde se usa, con `tr`:
// así no puede faltar una traducción y se revisan juntas.
//
// El idioma lo decide el núcleo (`get_language`: el elegido en «Ajustes» o, si no hay, el del
// sistema) y se fija una vez, antes de cargar la interfaz. Cambiarlo recarga la ventana: los
// textos de las constantes de los módulos se calculan al importarlos.

export type Lang = "es" | "en";

let current: Lang = "es";

/** Fija el idioma. Solo lo llama `main.tsx`, antes de importar el resto de la interfaz. */
export function setLang(lang: Lang) {
  current = lang;
  document.documentElement.lang = lang;
}

/** Idioma de la interfaz. */
export const lang = (): Lang => current;

/** El texto en el idioma de la interfaz. */
export const tr = <T extends string>(es: T, en: T): string => (current === "es" ? es : en);

/** «a, b y c» o «a, b and c». */
export function joinAnd(items: string[]): string {
  if (items.length < 2) return items.join("");
  return `${items.slice(0, -1).join(", ")} ${tr("y", "and")} ${items[items.length - 1]}`;
}
