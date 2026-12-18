import { Shield } from "lucide-react";

interface Props {
  values: string[];
  onChange: (values: string[]) => void;
}

export function Blacklist({ values, onChange }: Props) {
  return (
    <section className="flex-1 overflow-y-auto bg-paper">
      <div className="mx-auto grid max-w-2xl gap-4 px-6 py-5">
        <div className="grid gap-1">
          <h2 className="flex items-center gap-2 font-semibold">
            <Shield size={16} className="text-accent" /> 应用黑名单
          </h2>
          <p className="hint">
            在这些应用中按 Option+D 时，Pluck 不会读取选区、模拟复制或显示浮条。
          </p>
        </div>
        <label className="grid gap-1.5 font-medium">
          应用标识（Bundle ID）
          <textarea
            className="h-52 min-h-28 resize-y select-text rounded-lg border border-line bg-canvas p-3 font-mono text-xs font-normal leading-6 focus-visible:outline-accent"
            spellCheck={false}
            autoCorrect="off"
            autoCapitalize="none"
            placeholder={"com.apple.Safari\ncom.apple.mail"}
            value={values.join("\n")}
            onChange={(event) => onChange(event.currentTarget.value.split("\n"))}
          />
          <span className="hint font-normal">
            每行一个，保存时忽略空行与大小写重复项。删除对应行即可移出黑名单。
          </span>
        </label>
        <p className="hint">
          可在终端中查询应用标识。例如查询 Safari，请运行
          <code className="ml-1 select-text rounded bg-canvas px-1.5 py-1 text-ink">
            osascript -e 'id of app "Safari"'
          </code>
        </p>
      </div>
    </section>
  );
}
