import { PopupWindow } from "./windows/PopupWindow";
import { SettingsWindow } from "./windows/SettingsWindow";

export default function App({ label }: { label: string | null }) {
  switch (label) {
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
