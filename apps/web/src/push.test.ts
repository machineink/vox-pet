import { expect, test } from "bun:test";
import { hhmm, keyBytes, minutes } from "./push";

test("the VAPID key decodes to the 65-byte uncompressed point", () => {
  const key = "BA" + "A".repeat(85); // 0x04 then zeros: 65 bytes
  const bytes = keyBytes(key);
  expect(bytes.length).toBe(65);
  expect(bytes[0]).toBe(4);
});

test("quiet hours are minutes after midnight", () => {
  expect(hhmm(21 * 60)).toBe("21:00");
  expect(hhmm(8 * 60 + 5)).toBe("08:05");
  expect(minutes("07:30")).toBe(450);
  expect(minutes("24:00")).toBeUndefined();
  expect(minutes("7:30")).toBeUndefined();
});
