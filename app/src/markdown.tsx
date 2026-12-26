// Markdown y código con colores, compartidos por el explorador, el asistente y las
// conversaciones. Sin navegación ni recursos remotos dentro de la aplicación.

import { Highlight, Prism, type PrismTheme } from "prism-react-renderer";
import ReactMarkdown from "react-markdown";
import remarkGfm from "remark-gfm";
import { tr } from "./i18n";

export function Markdown({ text }: { text: string }) {
  return (
    <div className="markdown">
      <ReactMarkdown
        remarkPlugins={[remarkGfm]}
        components={{
          a: ({ children, href }) => (
            <span className="md-link" title={href}>
              {children}
            </span>
          ),
          code: ({ className, children }) => {
            const language = /language-(\w+)/.exec(className ?? "")?.[1];
            const code = String(children);
            // Los bloques llegan con salto de línea final; el código en línea, no.
            return code.includes("\n") ? (
              <CodeView text={code} name={`bloque.${language ?? "txt"}`} />
            ) : (
              <code className={className}>{children}</code>
            );
          },
          pre: ({ children }) => <>{children}</>,
          img: ({ alt, src }) => (
            <span className="muted" title={typeof src === "string" ? src : undefined}>
              {tr("[imagen: ", "[image: ")}{alt || tr("sin descripción", "no description")}]
            </span>
          ),
        }}
      >
        {text}
      </ReactMarkdown>
    </div>
  );
}

/** Lenguaje de Prism según la extensión; `null` si no hay gramática para él. */
const LANGUAGES: Record<string, string> = {
  py: "python",
  js: "javascript",
  mjs: "javascript",
  cjs: "javascript",
  jsx: "jsx",
  ts: "typescript",
  tsx: "tsx",
  json: "json",
  yaml: "yaml",
  yml: "yaml",
  md: "markdown",
  rs: "rust",
  go: "go",
  sql: "sql",
  html: "markup",
  xml: "markup",
  svg: "markup",
  swift: "swift",
  c: "c",
  h: "c",
  cpp: "cpp",
  kt: "kotlin",
};

function languageOf(name: string): string | null {
  const ext = name.toLowerCase().split(".").pop() ?? "";
  const language = LANGUAGES[ext];
  return language && Prism.languages[language] ? language : null;
}

/** Colores de sintaxis a partir de los tokens del tema: funcionan en claro y oscuro. */
const CODE_THEME: PrismTheme = {
  plain: { color: "var(--text)" },
  styles: [
    { types: ["comment", "prolog", "doctype", "cdata"], style: { color: "var(--muted)", fontStyle: "italic" } },
    { types: ["keyword", "selector", "important", "atrule", "tag"], style: { color: "var(--info-text)", fontWeight: "600" } },
    { types: ["string", "char", "attr-value", "inserted", "regex"], style: { color: "var(--success-text)" } },
    { types: ["number", "boolean", "constant", "symbol", "deleted"], style: { color: "var(--warning-text)" } },
    { types: ["function", "class-name", "builtin", "attr-name", "property"], style: { color: "var(--link)" } },
    { types: ["punctuation", "operator"], style: { color: "var(--text-secondary)" } },
  ],
};

export function CodeView({ text, name }: { text: string; name: string }) {
  const code = text.replace(/\n$/, "");
  const language = languageOf(name);
  if (!language) {
    return (
      <pre className="code-view">
        {code.split("\n").map((line, i) => (
          <span key={i} className="code-line">
            {line || " "}
            {"\n"}
          </span>
        ))}
      </pre>
    );
  }
  return (
    <Highlight code={code} language={language} theme={CODE_THEME}>
      {({ tokens, getLineProps, getTokenProps }) => (
        <pre className="code-view">
          {tokens.map((line, i) => {
            const { key: _lineKey, ...lineProps } = getLineProps({ line });
            return (
              <span key={i} {...lineProps} className="code-line">
                {line.map((token, j) => {
                  const { key: _tokenKey, ...tokenProps } = getTokenProps({ token });
                  return <span key={j} {...tokenProps} />;
                })}
                {"\n"}
              </span>
            );
          })}
        </pre>
      )}
    </Highlight>
  );
}
