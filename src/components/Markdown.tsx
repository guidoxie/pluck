import Markdown from "react-markdown";

export function TranslationText({ text }: { text: string }) {
  return (
    <div className="translation">
      <Markdown skipHtml disallowedElements={["a", "img"]} unwrapDisallowed>
        {text}
      </Markdown>
    </div>
  );
}
