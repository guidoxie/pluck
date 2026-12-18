function transform(text) {
  // 只校验语法，按原文排版，保留大整数、重复键和转义写法。
  try {
    JSON.parse(text);
  } catch {
    throw new Error("JSON 格式无效，请检查引号、逗号和括号。");
  }

  let result = "";
  let depth = 0;
  let opened = false;
  const newline = () => "\n" + "  ".repeat(depth);

  for (let i = 0; i < text.length; i++) {
    const ch = text[i];
    if (" \t\r\n".includes(ch)) continue;
    if (ch === "}" || ch === "]") {
      depth--;
      if (!opened) result += newline();
    } else if (opened) {
      result += newline();
    }
    opened = ch === "{" || ch === "[";
    if (opened) depth++;

    if (ch === '"') {
      const start = i;
      while (text[++i] !== '"') {
        if (text[i] === "\\") i++;
      }
      result += text.slice(start, i + 1);
    } else {
      result += ch;
      if (ch === ",") result += newline();
      if (ch === ":") result += " ";
    }
  }
  return result;
}
