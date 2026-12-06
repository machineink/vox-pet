import assert from "node:assert/strict";
import { test } from "node:test";
import { forward, isApi } from "./route.ts";

test("only /v1 goes to the server", () => {
  assert.ok(isApi("/v1"));
  assert.ok(isApi("/v1/pets"));
  assert.ok(!isApi("/v1x"));
  assert.ok(!isApi("/"));
  assert.ok(!isApi("/pkg/pet_wasm_bg.wasm"));
});

test("the dev sign-in header never crosses the edge", () => {
  const req = new Request("https://vox.pet/v1/pets", {
    headers: { "x-dev-user": "urn:vox:user:alice", "cf-connecting-ip": "203.0.113.9", authorization: "Bearer t" },
  });
  const out = forward(req);
  assert.equal(out.headers.get("x-dev-user"), null);
  assert.equal(out.headers.get("x-forwarded-for"), "203.0.113.9");
  assert.equal(out.headers.get("authorization"), "Bearer t");
});
