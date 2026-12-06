// pet-core in the browser. Every rule the app uses comes from here, so what the
// app predicts is what the server will decide. Call `loadRules()` once at start.
import init, * as wasm from "./pkg/pet_wasm.js";

export type {
  Action,
  ActionError,
  ActionRefused,
  Adopt,
  Millis,
  Mood,
  NameState,
  Pet,
  PetList,
  PetView,
  PushConfig,
  PushMessage,
  ReminderPrefs,
  Device,
  Species,
  SpeciesList,
  Stage,
  Stat,
  Stats,
  Status,
} from "./pkg/pet_wasm.js";

export const ACTIONS = ["feed", "play", "clean", "rest", "pet"] as const satisfies readonly wasm.Action[];
export const STATS = ["food", "energy", "hygiene", "happiness"] as const satisfies readonly wasm.Stat[];

let loaded: Promise<unknown> | undefined;

/** Loads the wasm module (from /pkg in the app, or from bytes in tests). */
export function loadRules(source?: BufferSource): Promise<unknown> {
  loaded ??= source ? Promise.resolve(wasm.initSync({ module: source })) : init({ module_or_path: "/pkg/pet_wasm_bg.wasm" });
  return loaded;
}

export const {
  petAdvance,
  petApply,
  petNextBelow,
  petReadyAt,
  petStatus,
  speciesStarter,
  checkName,
  apiLimits,
} = wasm;

/** Whether a thrown value is pet-core's refusal of an action. */
export function isActionError(e: unknown): e is wasm.ActionError {
  return typeof e === "object" && e !== null && "reason" in e;
}
