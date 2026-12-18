function transform(text) {
  const value = text.trim();
  if (!/^\d{10}(?:\d{3})?$/.test(value)) {
    throw new Error("请输入 10 位秒级或 13 位毫秒级时间戳。");
  }

  const seconds = value.length === 10;
  const date = new Date(Number(value) * (seconds ? 1000 : 1));
  const pad = (n) => String(n).padStart(2, "0");
  const day = [date.getFullYear(), pad(date.getMonth() + 1), pad(date.getDate())].join("-");
  const time = [date.getHours(), date.getMinutes(), date.getSeconds()].map(pad).join(":");
  const fraction = seconds ? "" : "." + String(date.getMilliseconds()).padStart(3, "0");

  return `${day} ${time}${fraction}`;
}
