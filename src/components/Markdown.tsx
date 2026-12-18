import Markdown, { type Components } from "react-markdown";
import remarkGfm from "remark-gfm";

// Keep the scroll container mounted as new rows stream in.
const components: Components = {
  table({ children }) {
    return (
      <div className="overflow-x-auto rounded-lg border border-line bg-paper">
        <table className="w-max min-w-full text-sm">{children}</table>
      </div>
    );
  },
};

export function TranslationText({ text }: { text: string }) {
  return (
    <div className="translation">
      <Markdown
        components={components}
        remarkPlugins={[[remarkGfm, { singleTilde: false }]]}
        skipHtml
        disallowedElements={["a", "img"]}
        unwrapDisallowed
      >
        {text}
      </Markdown>
    </div>
  );
}
