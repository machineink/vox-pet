// Predict, then confirm. A care action is applied locally with pet-core at
// server time so the pet reacts at once; the server's answer then replaces the
// prediction, whether it agrees or not.
import type { Action, Pet, PetView, Species, Status } from "./rules";
import { isActionError, petApply, petReadyAt, petStatus } from "./rules";
import { Refused } from "./api";

export interface CareState {
  /** The last snapshot the server confirmed. */
  confirmed: PetView;
  /** A local prediction waiting for the server, if any. */
  predicted?: Pet;
}

/** The snapshot to show: the prediction while one is pending. */
export function shownSnapshot(s: CareState): Pet {
  return s.predicted ?? s.confirmed.snapshot;
}

/** The pet as it is at `now` (server time). */
export function statusAt(s: CareState, species: Species, now: number): Status {
  return petStatus(shownSnapshot(s), species, now);
}

/** Milliseconds until `action` is ready, or 0. */
export function waitFor(s: CareState, species: Species, action: Action, now: number): number {
  const ready = petReadyAt(shownSnapshot(s), species, action);
  return ready === null ? 0 : Math.max(0, ready - now);
}

/** Applies `action` locally. Returns the new state, or the reason pet-core refuses. */
export function predict(s: CareState, species: Species, action: Action, now: number): CareState | { refused: string } {
  try {
    return { ...s, predicted: petApply(shownSnapshot(s), species, action, now) };
  } catch (e) {
    if (isActionError(e)) return { refused: e.reason };
    throw e;
  }
}

/** Folds the server's answer in. A refusal carries the server's pet too. */
export function confirm(answer: PetView | Refused): CareState {
  return { confirmed: answer instanceof Refused ? answer.body.pet : answer };
}
