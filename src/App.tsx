import { PopupWindow } from "./windows/PopupWindow";
import { SettingsWindow } from "./windows/SettingsWindow";

import { ToolbarWindow } from "./windows/ToolbarWindow";

export default function App({ label }: { label: string | null }) {
  switch (label) {
    case "toolbar":
      return <ToolbarWindow />;
    case "popup":
      return <PopupWindow />;
    case "settings":
      return <SettingsWindow />;
    default:
      return (
        <main className="grid h-full place-items-center bg-canvas">
          请在 Pluck 桌面应用中打开。
        </main>
      );
  }
}
