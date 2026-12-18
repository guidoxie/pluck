import { expect, test } from "bun:test";
import { runInNewContext } from "node:vm";

async function preset(name) {
  const script = await Bun.file(
    new URL(`../src-tauri/src/tools/${name}.js`, import.meta.url),
  ).text();
  return runInNewContext(`${script}\ntransform`);
}

const format = await preset("json");
const timestamp = await preset("timestamp");

test("JSON formatting preserves duplicate keys, integer precision and the original numbers", () => {
  const source = ' { "id" : 900719925474099312345, "id": [-0, 1.2300e+45, null, true] } ';
  const expected = `{
  "id": 900719925474099312345,
  "id": [
    -0,
    1.2300e+45,
    null,
    true
  ]
}`;
  expect(format(source)).toBe(expected);
  expect(format(expected)).toBe(expected);
});

test("JSON strings remain byte-for-byte intact including escapes, delimiters and spaces", () => {
  const literal = '"  🥑 \\\\ \\" [,{}:] \\n \\u4f60  "';
  expect(format(`[  ${literal} , { }, [ ] ]`)).toBe(`[\n  ${literal},\n  {},\n  []\n]`);
  for (const value of ["true", "false", "123", "null", "[]", "{}", literal]) {
    expect(format(` \n${value}\r\t`)).toBe(value);
  }
});

test("JSON rejects invalid syntax before formatting", () => {
  for (const input of ["", "  ", "[1,]", '{"a":1 "b":2}', '"unterminated', "00", "null true"]) {
    expect(() => format(input)).toThrow("JSON 格式无效");
  }
});

test("timestamps return only local date and time at the input precision", () => {
  for (const value of [
    "0000000000",
    "1700000000",
    "1700000000000",
    "1700000000007",
    "1719806400123",
  ]) {
    const seconds = value.length === 10;
    const ms = Number(value) * (seconds ? 1000 : 1);
    const offset = -new Date(ms).getTimezoneOffset();
    const shifted = new Date(ms + offset * 60000);
    const local = shifted
      .toISOString()
      .slice(0, seconds ? 19 : 23)
      .replace("T", " ");
    expect(timestamp(` \n${value}\t`)).toBe(local);
  }
});

test("timestamps reject ambiguous units and nondecimal input", () => {
  for (const input of ["", "2024-01-01", "1.7e9", "170000000", "17000000000", "17000000000000"]) {
    expect(() => timestamp(input)).toThrow("10 位秒级或 13 位毫秒级");
  }
});
