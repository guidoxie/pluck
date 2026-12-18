import { expect, test } from "bun:test";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { TranslationText } from "../src/components/Markdown";
import { TrialResult } from "../src/windows/settings/TrialPanel";

const render = (text) => renderToStaticMarkup(createElement(TranslationText, { text }));
const table = "| 名称 | 数量 |\n| --- | --- |\n| **苹果** | 3 |";

test("AI output renders a table between ordinary Markdown blocks", () => {
  const html = render(`清单\n\n${table}\n\n共 3 个`);
  expect(html).toMatch(/<p>清单<\/p>\s*<div [^>]*overflow-x-auto[^>]*><table\b/);
  expect(html).toContain("<thead><tr><th>名称</th><th>数量</th></tr></thead>");
  expect(html).toContain("<tbody><tr><td><strong>苹果</strong></td><td>3</td></tr></tbody>");
  expect(html).toMatch(/<\/table><\/div>\s*<p>共 3 个<\/p>/);
});

test("table cells preserve escaped pipes and column alignment", () => {
  const html = render("A | B | C\n:--- | :---: | ---:\na\\|b | `x\\|y` | 42");
  expect(html).toContain('<th style="text-align:left">A</th>');
  expect(html).toContain('<td style="text-align:left">a|b</td>');
  expect(html).toContain('<td style="text-align:center"><code>x|y</code></td>');
  expect(html).toContain('<td style="text-align:right">42</td>');
});

test("fenced code and single tildes remain literal", () => {
  const html = render(["~原文~", "", "```", table, "```"].join("\n"));
  expect(html).toContain("~原文~");
  expect(html).toContain(`<pre><code>${table}\n</code></pre>`);
  expect(html).not.toContain("<table");
});

test("table cells cannot inject HTML, images or active links", () => {
  const html = render(
    "| 资料 | 地址 |\n| --- | --- |\n| <b>名称</b> [说明](https://example.org) | https://example.org ![图](https://example.org/pic) <img src=x> |",
  );
  expect(html).toContain("<td>名称 说明</td>");
  expect(html).toContain("https://example.org");
  expect(html).not.toMatch(/<(?:b|a|img)\b|href=|src=/);
});

test("only AI trial results interpret Markdown", () => {
  const trial = (kind) => renderToStaticMarkup(createElement(TrialResult, { kind, text: table }));
  expect(trial("ai")).toContain("<table");
  const local = trial("tool");
  expect(local).toContain(table);
  expect(local).not.toContain("<table");
});
